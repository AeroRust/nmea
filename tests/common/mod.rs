use nmea::Decimal;

pub fn dec(input: &str) -> Decimal {
    input.parse().unwrap()
}
