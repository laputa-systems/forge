#[cfg(any(all(feature = "host", feature = "target"), not(any(feature = "host", feature = "target"))))]
compile_error!("exactly one of the isolated host/target features is required");

#[cfg(feature = "host")]
pub const N: u32 = 11;
#[cfg(feature = "target")]
pub const N: u32 = 13;
