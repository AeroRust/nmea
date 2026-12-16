use core::str;

use arrayvec::ArrayString;
use chrono::{Duration, NaiveDate, NaiveTime};
use nom::{
    IResult, Parser as _,
    branch::alt,
    bytes::complete::{tag, take, take_until, take_while, take_while_m_n},
    character::complete::{char, digit1, one_of},
    combinator::{all_consuming, eof, map, map_res, opt, recognize},
    sequence::terminated,
};

use crate::Error;
use crate::decimal::{Decimal, SCALE, decimal, parse_decimal, parse_decimal_prefix};

/// Parses a non-negative decimal field, rejecting an explicit minus sign even
/// for `-0`, and reporting any trailing unconsumed suffix as an EOF error.
/// Invalid field syntax reports a `Float` error at the unconsumed field.
fn parse_nonnegative_decimal(input: &str) -> IResult<&str, Decimal> {
    use nom::error::{Error, ErrorKind};
    let err = |s, k| nom::Err::Error(Error::new(s, k));

    let (rest, field) = take_until(",").parse(input)?;
    let (value, suffix) = parse_decimal_prefix(field).ok_or(err(field, ErrorKind::Float))?;
    if !suffix.is_empty() {
        return Err(err(suffix, ErrorKind::Eof));
    }
    if field.starts_with('-') {
        return Err(err(input, ErrorKind::MapRes));
    }
    Ok((rest, value))
}

pub fn parse_hms(i: &str) -> IResult<&str, NaiveTime> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u32>),
            map_res(take(2usize), parse_num::<u32>),
            parse_nonnegative_decimal,
        ),
        |(hour, minutes, sec)| -> core::result::Result<NaiveTime, &'static str> {
            if sec.is_negative() {
                return Err("Invalid time: second is negative");
            }
            if hour >= 24 {
                return Err("Invalid time: hour >= 24");
            }
            if minutes >= 60 {
                return Err("Invalid time: min >= 60");
            }
            if sec >= Decimal::from_scaled(60 * SCALE) {
                return Err("Invalid time: sec >= 60");
            }
            // Decimal has nanosecond resolution, so the scaled mantissa is the
            // number of nanoseconds within the second.
            let seconds = sec.scaled() / SCALE;
            let nanoseconds = sec.scaled() % SCALE;
            NaiveTime::from_hms_nano_opt(hour, minutes, seconds as u32, nanoseconds as u32)
                .ok_or("Invalid time")
        },
    )
    .parse(i)
}

/// The number of milliseconds in a second.
const MILLISECS_PER_SECOND: u32 = 1000;
/// The number of milliseconds in a minute.
const MILLISECS_PER_MINUTE: u32 = 60000;
/// The number of milliseconds in a hour.
const MILLISECS_PER_HOUR: u32 = 3600000;

/// Parses values like `125619,` and `125619.5,` to [`Duration`]
pub fn parse_duration_hms(i: &str) -> IResult<&str, Duration> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
            parse_nonnegative_decimal,
        ),
        |(hours, minutes, seconds)| -> core::result::Result<Duration, &'static str> {
            if hours >= 24 {
                return Err("Invalid time: hours >= 24");
            }
            if minutes >= 60 {
                return Err("Invalid time: minutes >= 60");
            }
            if seconds.is_negative() {
                return Err("Invalid time: seconds is negative");
            }
            if seconds >= Decimal::from_scaled(60 * SCALE) {
                return Err("Invalid time: seconds >= 60");
            }

            // We don't have to use checked operations as above checks limits number of milliseconds
            // to value within i64 bounds.
            let whole_seconds = seconds.scaled() / SCALE;
            let fractional_millis = (seconds.scaled() % SCALE + 500_000) / 1_000_000;
            Ok(Duration::milliseconds(
                i64::from(hours) * i64::from(MILLISECS_PER_HOUR)
                    + i64::from(minutes) * i64::from(MILLISECS_PER_MINUTE)
                    + whole_seconds * i64::from(MILLISECS_PER_SECOND)
                    + fractional_millis,
            ))
        },
    )
    .parse(i)
}

pub fn do_parse_lat_lon(i: &str) -> IResult<&str, (Decimal, Decimal)> {
    let (i, lat) = parse_coordinate(i, CoordinateAxis::Latitude)?;
    let (i, _) = char(',').parse(i)?;
    let (i, lat_dir) = one_of("NS").parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, lon) = parse_coordinate(i, CoordinateAxis::Longitude)?;
    let (i, _) = char(',').parse(i)?;
    let (i, lon_dir) = one_of("EW").parse(i)?;

    Ok((
        i,
        (
            if lat_dir == 'S' { -lat } else { lat },
            if lon_dir == 'W' { -lon } else { lon },
        ),
    ))
}

#[derive(Clone, Copy)]
enum CoordinateAxis {
    Latitude,
    Longitude,
}

fn parse_coordinate(i: &str, axis: CoordinateAxis) -> IResult<&str, Decimal> {
    let (degree_digits, maximum_degrees) = match axis {
        CoordinateAxis::Latitude => (2, 90),
        CoordinateAxis::Longitude => (3, 180),
    };
    let decimal_digits =
        |count| take_while_m_n(count, count, |character: char| character.is_ascii_digit());
    map_res(
        (
            map_res(decimal_digits(degree_digits), parse_num::<u16>),
            recognize((decimal_digits(2), opt((char('.'), digit1)))),
        ),
        |(degrees, minutes)| {
            let (whole_minutes, fraction) = minutes.split_once('.').unwrap_or((minutes, ""));
            let whole_minutes = parse_num::<u8>(whole_minutes)?;
            if degrees > maximum_degrees
                || whole_minutes >= 60
                || (degrees == maximum_degrees
                    && (whole_minutes != 0 || fraction.bytes().any(|byte| byte != b'0')))
            {
                return Err("Invalid geographic coordinate");
            }

            let minutes = parse_decimal(minutes)?;
            // Convert degrees + minutes to degrees while keeping the nine
            // fractional decimal digits of `Decimal`. The intermediate value is
            // at most (180 * 60) * 10^9, which fits comfortably in i128.
            let total_minutes =
                i128::from(degrees) * 60 * i128::from(SCALE) + i128::from(minutes.scaled());
            let degrees_scaled = (total_minutes + 30) / 60;
            Ok(Decimal::from_scaled(degrees_scaled as i64))
        },
    )
    .parse(i)
}

/// Parses the variation between magnetic north and true north.
///
/// The angle returned will be positive or negative depending on
/// the East or West direction.<br>
/// E.g:<br>
/// "14.2,E" => 14.2 <br>
/// "14.2,W" => -14.2 <br>
pub fn do_parse_magnetic_variation(i: &str) -> IResult<&str, Decimal> {
    let (i, variation_deg) = decimal(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, direction) = one_of("EW").parse(i)?;
    let variation_deg = match direction {
        'E' => variation_deg,
        'W' => -variation_deg,
        _ => unreachable!(),
    };
    Ok((i, variation_deg))
}

pub(crate) fn parse_lat_lon(i: &str) -> IResult<&str, Option<(Decimal, Decimal)>> {
    alt((map(tag(",,,"), |_| None), map(do_parse_lat_lon, Some))).parse(i)
}

pub(crate) fn parse_magnetic_variation(i: &str) -> IResult<&str, Option<Decimal>> {
    alt((
        map(tag(","), |_| None),
        map(do_parse_magnetic_variation, Some),
    ))
    .parse(i)
}

pub(crate) fn parse_date(i: &str) -> IResult<&str, NaiveDate> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
        ),
        |data| -> Result<NaiveDate, &'static str> {
            let (day, month, year) = (u32::from(data.0), u32::from(data.1), i32::from(data.2));

            // We only receive a 2digit year code in this message, this has the potential
            // to be ambiguous regarding the year. We assume that anything above 83 is 1900's, and
            // anything above 0 is 2000's.
            //
            // The reason for 83 is that NMEA0183 was released in 1983.
            // Parsing dates from ZDA messages is preferred, since it includes a 4 digit year.
            let year = match year {
                83..=99 => year + 1900,
                _ => year + 2000,
            };

            if !(1..=12).contains(&month) {
                return Err("Invalid month < 1 or > 12");
            }
            if !(1..=31).contains(&day) {
                return Err("Invalid day < 1 or > 31");
            }
            NaiveDate::from_ymd_opt(year, month, day).ok_or("Invalid date")
        },
    )
    .parse(i)
}

pub(crate) fn parse_num<I: str::FromStr>(data: &str) -> Result<I, &'static str> {
    data.parse::<I>().map_err(|_| "parse of number failed")
}

pub(crate) fn number<T: str::FromStr>(i: &str) -> IResult<&str, T> {
    map_res(digit1, parse_num).parse(i)
}

pub(crate) fn parse_number_in_range<T>(
    i: &str,
    lower_bound: T,
    upper_bound_inclusive: T,
) -> IResult<&str, T>
where
    T: PartialOrd + str::FromStr,
{
    map_res(number::<T>, |parsed_num| {
        if parsed_num < lower_bound || parsed_num > upper_bound_inclusive {
            return Err("Parsed number is outside of the expected range");
        }
        Ok(parsed_num)
    })
    .parse(i)
}

/// Parses a given `&str` slice to an owned `ArrayString` with a given `MAX_LEN`.
///
/// # Errors
///
/// If `&str` length > `MAX_LEN` it returns a [`Error::ParameterLength`] error.
pub(crate) fn array_string<const MAX_LEN: usize>(
    string: &str,
) -> Result<ArrayString<MAX_LEN>, Error<'_>> {
    ArrayString::from(string).map_err(|_| Error::ParameterLength {
        max_length: MAX_LEN,
        parameter_length: string.len(),
    })
}

pub(crate) fn parse_until_end(input: &str) -> IResult<&str, &str> {
    all_consuming(terminated(take_while(|_| true), eof)).parse(input)
}

#[cfg(test)]
mod tests {
    use crate::decimal::dec;

    use super::*;

    #[test]
    fn test_do_parse_lat_lon() {
        let (_, lat_lon) = do_parse_lat_lon("4807.038,N,01131.324,E").unwrap();
        assert_eq!(lat_lon.0, dec("48.1173"));
        assert_eq!(lat_lon.1, dec("11.522066667"));
    }

    #[test]
    fn test_parse_hms() {
        use chrono::Timelike;
        let (_, time) = parse_hms("125619,").unwrap();
        assert_eq!(time.hour(), 12);
        assert_eq!(time.minute(), 56);
        assert_eq!(time.second(), 19);
        assert_eq!(time.nanosecond(), 0);
        let (_, time) = parse_hms("125619.5,").unwrap();
        assert_eq!(time.hour(), 12);
        assert_eq!(time.minute(), 56);
        assert_eq!(time.second(), 19);
        assert_eq!(time.nanosecond(), 500_000_000);
    }

    #[test]
    fn test_parse_hms_boundaries() {
        use chrono::Timelike;
        let (_, time) = parse_hms("000000,").unwrap();
        assert_eq!((time.hour(), time.minute(), time.second()), (0, 0, 0));
        let (_, time) = parse_hms("235959.999,").unwrap();
        assert_eq!((time.hour(), time.minute(), time.second()), (23, 59, 59));
        assert_eq!(time.nanosecond(), 999_000_000);
    }

    #[test]
    fn test_parse_hms_rejects_invalid_time() {
        let map_res =
            |input| nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::MapRes));
        // hour >= 24
        assert_eq!(parse_hms("240000,"), Err(map_res("240000,")));
        // minutes >= 60
        assert_eq!(parse_hms("126000,"), Err(map_res("126000,")));
        // seconds >= 60 (no leap seconds)
        assert_eq!(parse_hms("125960,"), Err(map_res("125960,")));
        // negative seconds
        assert_eq!(parse_hms("1256-0,"), Err(map_res("-0,")));
        // non-numeric hour / minute
        assert!(parse_hms("ab5619,").is_err());
        assert!(parse_hms("12cd19,").is_err());
        // non-finite or non-numeric seconds
        assert!(parse_hms("1256inf,").is_err());
        assert!(parse_hms("1256NaN,").is_err());
        assert!(parse_hms("1256xx,").is_err());
        // truncated input
        assert!(parse_hms("").is_err());
        assert!(parse_hms("12").is_err());
        assert!(parse_hms("1256").is_err());
        // no terminating comma
        assert!(parse_hms("125619").is_err());
    }

    #[test]
    fn test_parse_duration_hms() {
        let (_, time) = parse_duration_hms("125619,").unwrap();
        assert_eq!(time.num_hours(), 12);
        assert_eq!(time.num_minutes(), 12 * 60 + 56);
        assert_eq!(time.num_seconds(), 12 * 60 * 60 + 56 * 60 + 19);
        assert_eq!(
            time.num_nanoseconds().unwrap(),
            (12 * 60 * 60 + 56 * 60 + 19) * 1_000_000_000
        );
        let (_, time) = parse_duration_hms("125619.5,").unwrap();
        assert_eq!(time.num_hours(), 12);
        assert_eq!(time.num_minutes(), 12 * 60 + 56);
        assert_eq!(time.num_seconds(), 12 * 60 * 60 + 56 * 60 + 19);
        assert_eq!(
            time.num_nanoseconds().unwrap(),
            (12 * 60 * 60 + 56 * 60 + 19) * 1_000_000_000 + 500_000_000
        );
    }

    #[test]
    fn test_parse_duration_hms_rejects_invalid_time() {
        let map_res =
            |input| nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::MapRes));
        // hours >= 24
        assert_eq!(parse_duration_hms("240000,"), Err(map_res("240000,")));
        // minutes >= 60
        assert_eq!(parse_duration_hms("126000,"), Err(map_res("126000,")));
        // seconds >= 60
        assert_eq!(parse_duration_hms("125960,"), Err(map_res("125960,")));
        // negative seconds
        assert_eq!(parse_duration_hms("1256-1,"), Err(map_res("-1,")));
        // non-finite or non-numeric seconds
        assert!(parse_duration_hms("1256inf,").is_err());
        assert!(parse_duration_hms("1256NaN,").is_err());
        // truncated input
        assert!(parse_duration_hms("").is_err());
        assert!(parse_duration_hms("1256").is_err());
    }

    #[test]
    fn test_parse_date() {
        let (_, date) = parse_date("180283").unwrap();
        assert_eq!(
            date,
            NaiveDate::from_ymd_opt(1983, 2, 18).expect("invalid time")
        );

        let (_, date) = parse_date("180299").unwrap();
        assert_eq!(
            date,
            NaiveDate::from_ymd_opt(1999, 2, 18).expect("invalid time")
        );

        let (_, date) = parse_date("311200").unwrap();
        assert_eq!(
            date,
            NaiveDate::from_ymd_opt(2000, 12, 31).expect("invalid time")
        );

        let (_, date) = parse_date("311282").unwrap();
        assert_eq!(
            date,
            NaiveDate::from_ymd_opt(2082, 12, 31).expect("invalid time")
        );
    }

    #[test]
    fn test_parse_date_rejects_invalid_date() {
        let map_res =
            |input| nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::MapRes));
        // month out of range
        assert_eq!(parse_date("010024"), Err(map_res("010024")));
        assert_eq!(parse_date("011324"), Err(map_res("011324")));
        // day out of range
        assert_eq!(parse_date("000124"), Err(map_res("000124")));
        assert_eq!(parse_date("320124"), Err(map_res("320124")));
        // day valid in general but not for the month
        assert_eq!(parse_date("310424"), Err(map_res("310424")));
        assert_eq!(parse_date("300224"), Err(map_res("300224")));
        // 29 February only in leap years
        assert!(parse_date("290224").is_ok());
        assert_eq!(parse_date("290223"), Err(map_res("290223")));
        // non-numeric and truncated input
        assert!(parse_date("ab0124").is_err());
        assert!(parse_date("0101").is_err());
        assert!(parse_date("").is_err());
    }

    #[test]
    fn test_do_parse_lat_lon_rejects_out_of_range() {
        // latitude degrees > 90
        assert!(do_parse_lat_lon("9100.000,N,01131.324,E").is_err());
        // latitude exactly 90 is valid, but nothing beyond it
        assert_eq!(
            do_parse_lat_lon("9000.000,N,01131.324,E"),
            Ok(("", (dec("90"), dec("11.522066667"))))
        );
        assert!(do_parse_lat_lon("9000.001,N,01131.324,E").is_err());
        // longitude exactly 180 is valid, but nothing beyond it
        assert_eq!(
            do_parse_lat_lon("4807.038,N,18000.000,W"),
            Ok(("", (dec("48.1173"), dec("-180"))))
        );
        assert!(do_parse_lat_lon("4807.038,N,18000.001,E").is_err());
        assert!(do_parse_lat_lon("4807.038,N,18100.000,E").is_err());
        // minutes >= 60
        assert!(do_parse_lat_lon("4860.000,N,01131.324,E").is_err());
        assert!(do_parse_lat_lon("4807.038,N,01160.000,E").is_err());
    }

    #[test]
    fn test_do_parse_lat_lon_rejects_bad_hemisphere() {
        // wrong letter for the axis
        assert!(do_parse_lat_lon("4807.038,E,01131.324,E").is_err());
        assert!(do_parse_lat_lon("4807.038,N,01131.324,N").is_err());
        // missing hemisphere
        assert!(do_parse_lat_lon("4807.038,,01131.324,E").is_err());
        assert!(do_parse_lat_lon("4807.038,N,01131.324,").is_err());
        // lowercase is not accepted
        assert!(do_parse_lat_lon("4807.038,n,01131.324,e").is_err());
    }

    #[test]
    fn test_parse_until_end() {
        assert_eq!(parse_until_end("abc,123*"), Ok(("", "abc,123*")));
        assert_eq!(parse_until_end(""), Ok(("", "")));
    }

    #[test]
    fn test_parse_magnetic_variation() {
        let (_, res) = parse_magnetic_variation("12,E").unwrap();
        assert_eq!(res.unwrap(), dec("12"));
        let (_, res) = parse_magnetic_variation("12,W").unwrap();
        assert_eq!(res.unwrap(), dec("-12"));

        let (_, res) = parse_magnetic_variation(",").unwrap();
        assert!(res.is_none());
        let (_, res) = parse_magnetic_variation(",,").unwrap();
        assert!(res.is_none());
        let (_, res) = parse_magnetic_variation(",W").unwrap();
        assert!(res.is_none());

        //missing direction
        let result = parse_magnetic_variation("12,");
        assert!(result.is_err());
        //illegal character for direction
        let result = parse_magnetic_variation("12,Q");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_array_string() {
        let result = array_string::<5>("12345");
        assert!(result.is_ok());

        let err_expected = Error::ParameterLength {
            max_length: 5,
            parameter_length: 6,
        };
        let result = array_string::<5>("123456");
        assert_eq!(result, Err(err_expected));
    }

    #[test]
    fn test_parse_number_in_range() {
        let result = parse_number_in_range::<u8>("12", 10, 20);
        assert!(result.is_ok());

        let result = parse_number_in_range::<u8>("9", 10, 20);
        let nom_error_expected = nom::error::Error::new("9", nom::error::ErrorKind::MapRes);
        let err = result.unwrap_err();
        assert_eq!(err, nom::Err::Error(nom_error_expected));

        let result = parse_number_in_range::<u8>("21", 10, 20);
        let nom_error_expected = nom::error::Error::new("21", nom::error::ErrorKind::MapRes);
        let err = result.unwrap_err();
        assert_eq!(err, nom::Err::Error(nom_error_expected));
    }

    #[test]
    fn test_parse_number() {
        let result = parse_num::<u8>("12");
        assert!(result.is_ok());

        let result = parse_num::<u8>("12.5");
        let err_expected = "parse of number failed";
        assert_eq!(result, Err(err_expected));

        // overflow, sign and empty input
        assert_eq!(parse_num::<u8>("256"), Err(err_expected));
        assert_eq!(parse_num::<u8>("-1"), Err(err_expected));
        assert_eq!(parse_num::<u8>(""), Err(err_expected));
        assert_eq!(parse_num::<i16>("-1"), Ok(-1));
    }

    #[test]
    fn test_number() {
        assert_eq!(number::<u16>("123,"), Ok((",", 123)));
        // only digits are consumed, so a sign is not a number
        assert!(number::<i16>("-1,").is_err());
        assert!(number::<u8>(",").is_err());
        // overflow is an error, not a wrap-around
        assert!(number::<u8>("256,").is_err());
    }

    #[test]
    fn test_parse_lat_lon() {
        assert_eq!(
            parse_lat_lon("4807.038,N,01131.324,E"),
            Ok(("", Some((dec("48.1173"), dec("11.522066667")))))
        );
        assert_eq!(parse_lat_lon(",,,,"), Ok((",", None)));

        let lat_lon = parse_lat_lon("51.5074,0.1278");
        let err_expected =
            nom::error::Error::new(".5074,0.1278", nom::error::ErrorKind::TakeWhileMN);
        let err = lat_lon.unwrap_err();
        assert_eq!(err, nom::Err::Error(err_expected));

        let lat_lon = parse_lat_lon("1234.567,N,09846.543,W");
        assert_eq!(
            lat_lon,
            Ok(("", Some((dec("12.576116667"), dec("-98.775716667")))))
        );

        let lat_lon = parse_lat_lon("0000.000,S,00000.000,E");
        assert_eq!(lat_lon, Ok(("", Some((dec("0"), dec("0"))))));

        let lat_lon = parse_lat_lon("1234.567,S,09846.543,E");
        assert_eq!(
            lat_lon,
            Ok(("", Some((dec("-12.576116667"), dec("98.775716667")))))
        );

        let lat_lon = parse_lat_lon("1234.567,S,09846.543,E");
        assert_eq!(
            lat_lon,
            Ok(("", Some((dec("-12.576116667"), dec("98.775716667")))))
        );

        assert_eq!(
            parse_lat_lon("40.7128,"),
            Err(nom::Err::Error(nom::error::Error::new(
                ".7128,",
                nom::error::ErrorKind::TakeWhileMN
            )))
        );

        let lat_lon = parse_lat_lon(", -74.0060");
        let err_expected = nom::error::Error::new(", -74.0060", nom::error::ErrorKind::TakeWhileMN);
        let err = lat_lon.unwrap_err();
        assert_eq!(err, nom::Err::Error(err_expected));

        let lat_lon = parse_lat_lon("abc,def");
        let err_expected = nom::error::Error::new("abc,def", nom::error::ErrorKind::TakeWhileMN);
        let err = lat_lon.unwrap_err();
        assert_eq!(err, nom::Err::Error(err_expected));
    }
}
