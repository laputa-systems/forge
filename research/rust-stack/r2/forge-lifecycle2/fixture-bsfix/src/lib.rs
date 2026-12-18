pub fn sqlite_version_number() -> i32 {
    unsafe { libsqlite3_sys::sqlite3_libversion_number() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_sqlite_is_linked() {
        assert!(super::sqlite_version_number() >= 3_000_000);
    }
}
