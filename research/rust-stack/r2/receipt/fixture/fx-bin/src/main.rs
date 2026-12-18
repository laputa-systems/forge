fn main() {
    println!("fx tag={} gen={} features={} compute={}", fx_lib::TAG, fx_lib::GEN, fx_lib::features(), fx_lib::compute(1000));
}
