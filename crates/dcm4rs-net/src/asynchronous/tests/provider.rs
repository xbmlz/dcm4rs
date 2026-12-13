//! Provider-side tests: C-GET/C-STORE sub-operations, cancel polling and services.

use super::*;

#[tokio::test]
async fn poll_cancel_reads_a_matching_cancel() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::cancel_request(7).expect("request")).await;
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_ignores_a_cancel_for_another_message() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::cancel_request(8).expect("request")).await;
    assert!(!poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_reports_nothing_when_the_socket_is_quiet() {
    let (mut server, _client) = peer_streams().await;
    assert!(!poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_rejects_another_command() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::echo_request(3).expect("request")).await;
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_answers_a_release_request() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_rejects_an_abort() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(
        &mut client,
        &Pdu::Abort {
            source: 1,
            reason: 0,
        },
        TEST_TIMEOUT,
    )
    .await
    .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_rejects_an_unexpected_pdu() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(&mut client, &Pdu::ReleaseResponse, TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn a_stray_cancel_is_ignored() {
    let (mut server, mut client) = peer_streams().await;
    let serve = tokio::spawn(async move {
        let config = ScpConfig::default();
        let handler = ();
        serve_commands(&mut server, config, &[], &handler).await
    });
    write_command(&mut client, &dimse::cancel_request(3).expect("request")).await;
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("write");
    match read_pdu(&mut client, TEST_TIMEOUT).await.expect("response") {
        Pdu::ReleaseResponse => {}
        other => panic!("unexpected PDU: {other:?}"),
    }
    serve.await.expect("task").expect("serve");
}

#[test]
fn commit_instances_rejects_unusable_requests() {
    let sop_class = protocol::STORAGE_COMMITMENT_PUSH_MODEL;
    let handler = CommitHandler { fail: false };
    let request = protocol::storage_commitment_request_dataset(
        "2.25.1",
        &[StorageCommitmentItem {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.2".to_owned(),
        }],
    )
    .write(TransferSyntax::ExplicitVrLittleEndian)
    .expect("write");
    let empty = DataSet::new()
        .write(TransferSyntax::ExplicitVrLittleEndian)
        .expect("write");

    assert_eq!(
        commit_instances(&handler, &[], 1, sop_class, &request).unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(&handler, &[accepted(true, "1.2.3")], 1, sop_class, &request).unwrap_err(),
        dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
    );
    assert_eq!(
        commit_instances(
            &handler,
            &[accepted(false, sop_class)],
            1,
            sop_class,
            &request
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(
            &handler,
            &[accepted(true, sop_class)],
            1,
            sop_class,
            &[0xFF, 0xFF]
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(&handler, &[accepted(true, sop_class)], 1, sop_class, &empty).unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    let failing = CommitHandler { fail: true };
    assert_eq!(
        commit_instances(
            &failing,
            &[accepted(true, sop_class)],
            1,
            sop_class,
            &request
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
}

#[tokio::test]
async fn a_pending_get_response_is_ignored_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_PENDING),
        )
        .await;
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_SUCCESS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let result = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect("get");
    assert!(result.is_success());
    server.await.expect("server task");
}

#[tokio::test]
async fn a_c_store_without_data_is_answered_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(&mut stream, 3, c_store_command(message_id, false)).await;

        let response = command_bytes(
            read_pdu(&mut stream, timeout())
                .await
                .expect("c-store response"),
        );
        let set = dimse::decode(&response).expect("decode c-store response");
        assert_eq!(
            set.u16(dimse::COMMAND_FIELD).expect("command field"),
            dimse::C_STORE_RESPONSE
        );
        assert_eq!(
            set.u16(dimse::STATUS).expect("status"),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_SUCCESS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let mut called = false;
    let result = scu
        .get(GET, &DataSet::new(), |_request| {
            called = true;
            Ok(StoreResponse::success())
        })
        .await
        .expect("get");
    assert!(!called);
    assert!(result.is_success());
    server.await.expect("server task");
}

#[tokio::test]
async fn a_second_c_store_after_a_callback_error_is_answered_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        let data = encoded_dataset();
        send_command_set(&mut stream, 3, c_store_command(10, true)).await;
        send_data_set(&mut stream, 3, data.clone()).await;
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("first c-store response");

        send_command_set(&mut stream, 3, c_store_command(11, true)).await;
        send_data_set(&mut stream, 3, data).await;
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("second c-store response");

        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(GET, &DataSet::new(), |_request| {
            Err(Error::Dimse("stop storing".to_owned()))
        })
        .await
        .expect_err("the callback error");
    assert!(matches!(error, Error::Dimse(_)));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_get_aborted_by_the_peer_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        write_pdu(
            &mut stream,
            &Pdu::Abort {
                source: 2,
                reason: 0,
            },
            timeout(),
        )
        .await
        .expect("abort");
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("abort");
    assert!(matches!(error, Error::Dimse(message) if message.contains("aborted")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_get_released_by_the_peer_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        write_pdu(&mut stream, &Pdu::ReleaseRequest, timeout())
            .await
            .expect("release request");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release response");
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("release");
    assert!(matches!(error, Error::Dimse(message) if message.contains("released")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_data_set_where_a_command_is_expected_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        send_data_set(&mut stream, 1, vec![0]).await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("data set");
    assert!(matches!(error, Error::Dimse(message) if message.contains("data set")));
    server.await.expect("server task");
}

#[tokio::test]
async fn an_unexpected_command_during_get_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(
            &mut stream,
            1,
            dimse::echo_request(message_id).expect("echo request"),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("unexpected command");
    assert!(matches!(error, Error::Dimse(message) if message.contains("unexpected command")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_store_without_an_accepted_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.store(CT, "1.2.3", &DataSet::new()).await {
        Err(Error::Dimse(message)) => assert!(message.contains("accepted no context")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_store_with_an_encapsulated_transfer_syntax_is_sent() {
    let encapsulated = "1.2.840.10008.1.2.4.50";
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![context(3, encapsulated)]),
            timeout(),
        )
        .await
        .expect("accept");
        let command = match read_pdu(&mut stream, timeout()).await {
            Ok(Pdu::PData(pdvs)) => pdvs.into_iter().next().expect("command").data,
            other => panic!("unexpected PDU: {other:?}"),
        };
        let message_id = match dimse::parse_command(&command).expect("command") {
            Command::Store { message_id, .. } => message_id,
            other => panic!("unexpected command: {other:?}"),
        };
        let _ = read_pdu(&mut stream, timeout()).await;
        let response = dimse::store_response(CT, "1.2.3", message_id, dimse::STATUS_SUCCESS)
            .expect("response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 3,
                command: true,
                last: true,
                data: response,
            }]),
            timeout(),
        )
        .await
        .expect("response");
    });
    let proposals = [ContextProposal::new(3, CT, &[encapsulated])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let response = scu
        .store(CT, "1.2.3", &store_dataset())
        .await
        .expect("store");
    assert!(response.is_success());
    server.await.expect("server task");
}

#[tokio::test]
async fn a_store_with_an_unknown_transfer_syntax_is_reported() {
    let unknown = "1.2.3";
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![context(3, unknown)]),
            timeout(),
        )
        .await
        .expect("accept");
    });
    let proposals = [ContextProposal::new(3, CT, &[unknown])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    match scu.store(CT, "1.2.3", &DataSet::new()).await {
        Err(Error::Dimse(message)) => assert!(message.contains("unknown transfer syntax")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_find_continues_after_a_pending_warning() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let command = command_bytes(read_pdu(&mut stream, timeout()).await.expect("command"));
        let set = dimse::decode(&command).expect("decode command");
        let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
        let _ = read_pdu(&mut stream, timeout()).await.expect("query");

        let mut dataset = DataSet::new();
        let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("FOUND^PATIENT"));
        let data = dataset
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("find result");

        let pending = dimse::find_response(FIND, message_id, dimse::STATUS_PENDING_WARNING, true)
            .expect("pending response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: pending,
            }]),
            timeout(),
        )
        .await
        .expect("pending command");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: false,
                last: true,
                data,
            }]),
            timeout(),
        )
        .await
        .expect("pending data");

        let final_response = dimse::find_response(FIND, message_id, dimse::STATUS_SUCCESS, false)
            .expect("final response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: final_response,
            }]),
            timeout(),
        )
        .await
        .expect("final command");
    });

    let proposals = [ContextProposal::new(1, FIND, &["1.2.840.10008.1.2.1"])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let mut names = Vec::new();
    let status = scu
        .find(FIND, &DataSet::new(), |response| {
            names.push(response.string(PATIENT_NAME)?.to_string());
            Ok(())
        })
        .await
        .expect("find");
    assert_eq!(status, dimse::STATUS_SUCCESS);
    assert_eq!(names, vec!["FOUND^PATIENT"]);
    server.await.expect("server task");
}
