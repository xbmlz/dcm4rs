//! Instance Availability Notification (IAN) data set construction and parsing.

use super::*;

const STUDIES_SEQUENCE: Tag = Tag::new(0x0008, 0x1190);
const SERIES_SEQUENCE: Tag = Tag::new(0x0008, 0x1115);
const INSTANCES_SEQUENCE: Tag = Tag::new(0x0008, 0x1140);
const REFERENCED_SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x1150);
const REFERENCED_SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x1155);
const INSTANCE_AVAILABILITY: Tag = Tag::new(0x0008, 0x0056);
const STUDY_INSTANCE_UID: Tag = Tag::new(0x0020, 0x000d);
const SERIES_INSTANCE_UID: Tag = Tag::new(0x0020, 0x000e);

/// The Instance Availability Notification SOP Class (`1.2.840.10008.5.1.4.33`).
pub const INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS: &str = "1.2.840.10008.5.1.4.33";

/// How available an instance is, as carried in Instance Availability (0008,0056).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceAvailability {
    /// The instance is available online.
    Online,
    /// The instance is available nearline.
    Nearline,
    /// The instance is available offline.
    Offline,
    /// The instance is not available.
    Unavailable,
}

impl InstanceAvailability {
    /// The DICOM enumerated value.
    pub fn code(self) -> &'static str {
        match self {
            Self::Online => "ONLINE",
            Self::Nearline => "NEARLINE",
            Self::Offline => "OFFLINE",
            Self::Unavailable => "UNAVAILABLE",
        }
    }

    /// Parse a DICOM enumerated value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "ONLINE" => Ok(Self::Online),
            "NEARLINE" => Ok(Self::Nearline),
            "OFFLINE" => Ok(Self::Offline),
            "UNAVAILABLE" => Ok(Self::Unavailable),
            other => Err(Error::Dimse(format!(
                "unknown instance availability {other}"
            ))),
        }
    }
}

/// One instance and how available it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceAvailabilityItem {
    /// SOP Class UID.
    pub sop_class: String,
    /// SOP Instance UID.
    pub sop_instance: String,
    /// Availability of the instance.
    pub availability: InstanceAvailability,
}

/// One series and the instances it contributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeriesAvailability {
    /// Series Instance UID.
    pub series_instance_uid: String,
    /// Instances in the series.
    pub instances: Vec<InstanceAvailabilityItem>,
}

/// One study and the series it contributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudyAvailability {
    /// Study Instance UID.
    pub study_instance_uid: String,
    /// Series in the study.
    pub series: Vec<SeriesAvailability>,
}

/// The attribute list of an Instance Availability Notification N-CREATE request (PS3.4 J.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceAvailabilityNotification {
    /// Studies whose instances have become available.
    pub studies: Vec<StudyAvailability>,
}

impl InstanceAvailabilityNotification {
    /// Build the attribute list of the N-CREATE request.
    pub fn to_dataset(&self) -> Result<DataSet> {
        let studies = self
            .studies
            .iter()
            .map(|study| {
                let mut item = DataSet::new();
                item.set_string(STUDY_INSTANCE_UID, Vr::Ui, &study.study_instance_uid);
                let series = study
                    .series
                    .iter()
                    .map(|series| {
                        let mut item = DataSet::new();
                        item.set_string(SERIES_INSTANCE_UID, Vr::Ui, &series.series_instance_uid);
                        let instances = series
                            .instances
                            .iter()
                            .map(|instance| {
                                let mut item = DataSet::new();
                                item.set_string(
                                    REFERENCED_SOP_CLASS_UID,
                                    Vr::Ui,
                                    &instance.sop_class,
                                );
                                item.set_string(
                                    REFERENCED_SOP_INSTANCE_UID,
                                    Vr::Ui,
                                    &instance.sop_instance,
                                );
                                item.set_string(
                                    INSTANCE_AVAILABILITY,
                                    Vr::Cs,
                                    instance.availability.code(),
                                );
                                item
                            })
                            .collect();
                        item.set_sequence(INSTANCES_SEQUENCE, instances);
                        item
                    })
                    .collect();
                item.set_sequence(SERIES_SEQUENCE, series);
                item
            })
            .collect();
        let mut set = DataSet::new();
        set.set_sequence(STUDIES_SEQUENCE, studies);
        Ok(set)
    }

    /// Parse the attribute list of the N-CREATE request.
    pub fn from_dataset(dataset: &DataSet) -> Result<Self> {
        let mut studies = Vec::new();
        for study in dataset.sequence(STUDIES_SEQUENCE)? {
            let mut series_items = Vec::new();
            for series in study.sequence(SERIES_SEQUENCE)? {
                let mut instances = Vec::new();
                for instance in series.sequence(INSTANCES_SEQUENCE)? {
                    let availability = InstanceAvailability::parse(
                        instance.string(INSTANCE_AVAILABILITY)?.as_ref(),
                    )?;
                    instances.push(InstanceAvailabilityItem {
                        sop_class: instance.string(REFERENCED_SOP_CLASS_UID)?.into_owned(),
                        sop_instance: instance.string(REFERENCED_SOP_INSTANCE_UID)?.into_owned(),
                        availability,
                    });
                }
                series_items.push(SeriesAvailability {
                    series_instance_uid: series.string(SERIES_INSTANCE_UID)?.into_owned(),
                    instances,
                });
            }
            studies.push(StudyAvailability {
                study_instance_uid: study.string(STUDY_INSTANCE_UID)?.into_owned(),
                series: series_items,
            });
        }
        Ok(Self { studies })
    }
}
