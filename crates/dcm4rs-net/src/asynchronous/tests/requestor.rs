//! Requestor-side tests: association, echo, release and C-GET cancellation.

use super::*;

#[tokio::test]
async fn a_c_get_release_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("release");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_abort_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(
        &mut client,
        &Pdu::Abort {
            source: 1,
            reason: 0,
        },
        TEST_TIMEOUT,
    )
    .await
    .expect("abort");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_unexpected_pdu_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(&mut client, &Pdu::ReleaseResponse, TEST_TIMEOUT)
        .await
        .expect("release response");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_store_response_on_the_wrong_context_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    let response = dimse::store_response(CT_SOP_CLASS, "2.25.1", 100, dimse::STATUS_SUCCESS)
        .expect("response");
    let pdvs = protocol::command_pdvs(&response, MAX_PDU_LENGTH as usize, 5).expect("pdvs");
    write_pdu(&mut client, &Pdu::PData(pdvs), TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn an_association_rejection_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &Pdu::AssociateReject {
                result: 1,
                source: 1,
                reason: 2,
            },
            timeout(),
        )
        .await
        .expect("reject");
    });
    let error = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Rejected { .. }));
    server.await.expect("server task");
}

#[tokio::test]
async fn an_accept_without_the_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(&mut stream, &acceptance(Vec::new()), timeout())
            .await
            .expect("accept");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_rejected_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        let mut context = accepted_context();
        context.result = CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED;
        context.transfer_syntaxes.clear();
        write_pdu(&mut stream, &acceptance(vec![context]), timeout())
            .await
            .expect("accept");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn an_unexpected_association_response_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(&mut stream, &Pdu::ReleaseResponse, timeout())
            .await
            .expect("release response");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Pdu(message) => assert!(message.contains("expected an A-ASSOCIATE-AC")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_failed_echo_status_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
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
        let response = response(message_id, dimse::C_ECHO_RESPONSE, 0xC000);
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![crate::pdu::Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: response,
            }]),
            timeout(),
        )
        .await
        .expect("response");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.echo().await {
        Err(Error::Dimse(message)) => assert!(message.contains("0xC000"), "{message}"),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_release_during_echo_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let _ = read_pdu(&mut stream, timeout()).await.expect("command");
        write_pdu(&mut stream, &Pdu::ReleaseRequest, timeout())
            .await
            .expect("release request");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release response");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.echo().await {
        Err(Error::Dimse(message)) => assert!(message.contains("released")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn an_abort_during_release_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release request");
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
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.release().await {
        Err(Error::Dimse(message)) => assert!(message.contains("aborted")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}
