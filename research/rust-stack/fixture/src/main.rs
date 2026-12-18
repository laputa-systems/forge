include!(concat!(env!("OUT_DIR"), "/generated.rs"));

fn observed() -> u32 {
    GENERATED + leaf::N + make_number::host_generated!()
}

fn main() {
    println!("{}", observed());
}

#[test]
fn observes_host_target_and_generated_inputs() {
    assert_eq!(observed(), env!("FIXTURE_EXPECTED").parse::<u32>().unwrap());
}
