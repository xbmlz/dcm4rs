//! C-STORE a Part 10 file to an SCP.
//!
//! ```text
//! cargo run -p dcm4rs-net --example scu_store -- 127.0.0.1:11112 image.dcm
//! ```

use dcm4rs::dictionary::tags;
use dcm4rs::DicomFile;
use dcm4rs_net::{uid, ContextProposal, Scu, ScuConfig, SUPPORTED_TRANSFER_SYNTAXES};

fn main() -> dcm4rs_net::Result<()> {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_store <host:port> <file.dcm>");
        std::process::exit(2);
    });
    let path = args.next().unwrap_or_else(|| {
        eprintln!("usage: scu_store <host:port> <file.dcm>");
        std::process::exit(2);
    });

    let file = DicomFile::read_file(&path)?;
    let sop_class = file.dataset.string(tags::SOP_CLASS_UID)?.into_owned();
    let sop_instance = file.dataset.string(tags::SOP_INSTANCE_UID)?.into_owned();
    let syntax = file.transfer_syntax()?;

    // Propose the file's transfer syntax first; encapsulated files can also be transcoded by
    // the SCP from native Pixel Data if needed.
    let mut syntaxes = vec![syntax.uid()];
    for candidate in SUPPORTED_TRANSFER_SYNTAXES {
        if *candidate != syntax.uid() {
            syntaxes.push(candidate);
        }
    }
    let proposals = [
        ContextProposal::new(1, uid::VERIFICATION, &[uid::EXPLICIT_VR_LITTLE_ENDIAN]),
        ContextProposal::new(3, sop_class.clone(), &syntaxes),
    ];
    let mut scu = Scu::connect_with_contexts(&addr, &ScuConfig::default(), &proposals)?;
    scu.echo()?;
    let response = scu.store(&sop_class, &sop_instance, &file.dataset)?;
    if response.status != 0 {
        eprintln!("C-STORE failed with status 0x{:04X}", response.status);
        std::process::exit(1);
    }
    println!("stored {sop_instance} ({sop_class}) in {syntax:?}");
    scu.release()?;
    Ok(())
}
