pub type Key = [u8; 32];

pub static REPORT_KEY: Option<Key> = match option_env!("HUSS_REPORT_KEY") {
    None => None,
    Some(hex) if hex.is_empty() => None,
    Some(hex) => Some(parse(hex)),
};

const MALFORMED: &str = "HUSS_REPORT_KEY must be 64 lowercase hex digits";

const fn parse(hex: &str) -> Key {
    let hex = hex.as_bytes();
    assert!(hex.len() == 64, "{}", MALFORMED);
    let mut key = [0; 32];
    let mut index = 0;
    while index < key.len() {
        key[index] = digit(hex[2 * index]) * 16 + digit(hex[2 * index + 1]);
        index += 1;
    }
    key
}

const fn digit(hex: u8) -> u8 {
    match hex {
        b'0'..=b'9' => hex - b'0',
        b'a'..=b'f' => hex - b'a' + 10,
        _ => panic!("{}", MALFORMED),
    }
}
