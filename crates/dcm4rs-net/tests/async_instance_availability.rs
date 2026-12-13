//! A loopback Instance Availability Notification association over Tokio.

use std::sync::Arc;

use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, InstanceAvailability, InstanceAvailabilityItem,
    InstanceAvailabilityNotification, NCreateRequest, NResponse, ScpConfig, ScpHandler, ScuConfig,
    SeriesAvailability, StudyAvailability, INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
};

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct NotificationHandler;

impl ScpHandler for NotificationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn n_create(&self, request: NCreateRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        let notification = InstanceAvailabilityNotification::from_dataset(request.dataset)?;
        assert_eq!(notification.studies.len(), 1);
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }
}

fn notification() -> InstanceAvailabilityNotification {
    InstanceAvailabilityNotification {
        studies: vec![StudyAvailability {
            study_instance_uid: "1.2.3".to_owned(),
            series: vec![SeriesAvailability {
                series_instance_uid: "1.2.3.4".to_owned(),
                instances: vec![InstanceAvailabilityItem {
                    sop_class: CT.to_owned(),
                    sop_instance: "1.2.3.4.5".to_owned(),
                    availability: InstanceAvailability::Offline,
                }],
            }],
        }],
    }
}

fn proposals() -> [ContextProposal; 1] {
    [ContextProposal::new(
        1,
        INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
        &[EXPLICIT_LE],
    )]
}

#[tokio::test]
async fn an_instance_availability_notification_is_delivered_async() {
    let handler: Arc<dyn ScpHandler> = Arc::new(NotificationHandler);
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals())
        .await
        .expect("associate");

    let sent = notification();
    let response = scu
        .notify_instance_availability(&sent)
        .await
        .expect("notify");
    assert!(response.is_success());

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
}
