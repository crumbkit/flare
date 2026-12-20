use super::HeldPort;
use crate::codes::Failed;
use crumbkit::{Call, Failure as _, Recovery, Then};

#[test]
fn a_held_hosted_port_asks_for_the_holder_to_stop_before_flare_serve_runs_again() {
    let serve = Call::new(&["serve"]);
    let failed = Failed::PortInUse {
        port: 443,
        held: HeldPort::Hosted,
        again: None,
    };
    assert_eq!(
        failed.recovery(),
        Recovery::after(
            "stop the program that holds port 443, which hosted.listen in the config names",
            Then::Run(serve.clone()),
        )
    );
    let again = serve.value("config", "hosted.json");
    let failed = Failed::PortInUse {
        port: 443,
        held: HeldPort::Hosted,
        again: Some(again.clone()),
    };
    assert_eq!(
        failed.recovery(),
        Recovery::after(
            "stop the program that holds port 443, which hosted.listen in the config names",
            Then::Run(again),
        )
    );
}
