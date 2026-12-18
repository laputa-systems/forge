extern crate proc_macro;
use proc_macro::TokenStream;

#[proc_macro]
pub fn host_generated(_tokens: TokenStream) -> TokenStream {
    (leaf::N + 5).to_string().parse().unwrap()
}
