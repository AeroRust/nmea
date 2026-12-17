use core::str;

use arrayvec::ArrayString;
use jiff::SignedDuration;
use jiff::civil::{Date, Time};
use nom::{
    IResult, Parser as _,
    branch::alt,
    bytes::complete::{tag, take, take_until, take_while, take_while_m_n},
    character::complete::{char, digit1, one_of},
    combinator::{all_consuming, eof, map, map_parser, map_res, opt, recognize},
    sequence::terminated,
};

// `std` builds get these float methods from inherent impls, but `no_std`
// needs the `FloatCore` trait in scope.
#[allow(unused_imports)]
use num_traits::float::FloatCore as _;

use crate::Error;
use crate::sentences::float::{float32, float64, parse_f64};

pub fn parse_hms(i: &str) -> IResult<&str, Time> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u32>),
            map_res(take(2usize), parse_num::<u32>),
            map_parser(take_until(","), all_consuming(float64)),
        ),
        |(hour, minutes, sec)| -> core::result::Result<Time, &'static str> {
            if !sec.is_finite() {
                return Err("Invalid time: second is not finite");
            }
            if sec.is_sign_negative() {
                return Err("Invalid time: second is negative");
            }
            if hour >= 24 {
                return Err("Invalid time: hour >= 24");
            }
            if minutes >= 60 {
                return Err("Invalid time: min >= 60");
            }
            if sec >= 60. {
                return Err("Invalid time: sec >= 60");
            }
            Time::new(
                hour as i8,
                minutes as i8,
                sec.trunc() as i8,
                (sec.fract() * 1_000_000_000f64).round() as i32,
            )
            .map_err(|_| "Invalid time")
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

/// Parses values like `125619,` and `125619.5,` to [`SignedDuration`]
pub fn parse_duration_hms(i: &str) -> IResult<&str, SignedDuration> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
            map_parser(take_until(","), all_consuming(float32)),
        ),
        |(hours, minutes, seconds)| -> core::result::Result<SignedDuration, &'static str> {
            if hours >= 24 {
                return Err("Invalid time: hours >= 24");
            }
            if minutes >= 60 {
                return Err("Invalid time: minutes >= 60");
            }
            if !seconds.is_finite() {
                return Err("Invalid time: seconds is not finite");
            }
            if seconds < 0.0 {
                return Err("Invalid time: seconds is negative");
            }
            if seconds >= 60. {
                return Err("Invalid time: seconds >= 60");
            }

            // We don't have to use checked operations as above checks limits number of milliseconds
            // to value within i64 bounds.
            Ok(SignedDuration::from_millis(
                i64::from(hours) * i64::from(MILLISECS_PER_HOUR)
                    + i64::from(minutes) * i64::from(MILLISECS_PER_MINUTE)
                    + (seconds.trunc() as i64) * i64::from(MILLISECS_PER_SECOND)
                    + (seconds.fract() * 1_000f32).round() as i64,
            ))
        },
    )
    .parse(i)
}

pub fn do_parse_lat_lon(i: &str) -> IResult<&str, (f64, f64)> {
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

fn parse_coordinate(i: &str, axis: CoordinateAxis) -> IResult<&str, f64> {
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
            let minutes = parse_f64(minutes)?;
            Ok(f64::from(degrees) + minutes / 60.0)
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
pub fn do_parse_magnetic_variation(i: &str) -> IResult<&str, f32> {
    let (i, variation_deg) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, direction) = one_of("EW").parse(i)?;
    let variation_deg = match direction {
        'E' => variation_deg,
        'W' => -variation_deg,
        _ => unreachable!(),
    };
    Ok((i, variation_deg))
}

pub(crate) fn parse_lat_lon(i: &str) -> IResult<&str, Option<(f64, f64)>> {
    alt((map(tag(",,,"), |_| None), map(do_parse_lat_lon, Some))).parse(i)
}

pub(crate) fn parse_magnetic_variation(i: &str) -> IResult<&str, Option<f32>> {
    alt((
        map(tag(","), |_| None),
        map(do_parse_magnetic_variation, Some),
    ))
    .parse(i)
}

pub(crate) fn parse_date(i: &str) -> IResult<&str, Date> {
    map_res(
        (
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
            map_res(take(2usize), parse_num::<u8>),
        ),
        |data| -> Result<Date, &'static str> {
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
            Date::new(year as i16, month as i8, day as i8).map_err(|_| "Invalid date")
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

/// Serde adapter for optional durations encoded as fractional seconds.
///
/// This preserves the existing wire format (for example `15839.17` for
/// 4h 23m 59.17s) used by the waypoint-time sentences.
#[cfg(feature = "serde")]
pub(crate) mod serde_duration {
    use jiff::SignedDuration;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(duration: &Option<SignedDuration>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match duration {
            Some(duration) => serializer.serialize_f64(duration.as_secs_f64()),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<SignedDuration>, D::Error>
    where
        D: Deserializer<'de>,
    {
        Option::<f64>::deserialize(deserializer)?
            .map(SignedDuration::try_from_secs_f64)
            .transpose()
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {

    use approx::assert_relative_eq;

    use super::*;

    #[test]
    fn test_do_parse_lat_lon() {
        let (_, lat_lon) = do_parse_lat_lon("4807.038,N,01131.324,E").unwrap();
        assert_relative_eq!(lat_lon.0, 48. + 7.038 / 60.);
        assert_relative_eq!(lat_lon.1, 11. + 31.324 / 60.);
    }

    #[test]
    fn test_parse_hms() {
        let (_, time) = parse_hms("125619,").unwrap();
        assert_eq!(time.hour(), 12);
        assert_eq!(time.minute(), 56);
        assert_eq!(time.second(), 19);
        assert_eq!(time.subsec_nanosecond(), 0);
        let (_, time) = parse_hms("125619.5,").unwrap();
        assert_eq!(time.hour(), 12);
        assert_eq!(time.minute(), 56);
        assert_eq!(time.second(), 19);
        assert_eq!(time.subsec_nanosecond(), 500_000_000);
    }

    #[test]
    fn test_parse_hms_boundaries() {
        let (_, time) = parse_hms("000000,").unwrap();
        assert_eq!((time.hour(), time.minute(), time.second()), (0, 0, 0));
        let (_, time) = parse_hms("235959.999,").unwrap();
        assert_eq!((time.hour(), time.minute(), time.second()), (23, 59, 59));
        assert_eq!(time.subsec_nanosecond(), 999_000_000);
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
        assert_eq!(parse_hms("1256-0,"), Err(map_res("1256-0,")));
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
        assert_eq!(time.as_hours(), 12);
        assert_eq!(time.as_mins(), 12 * 60 + 56);
        assert_eq!(time.as_secs(), 12 * 60 * 60 + 56 * 60 + 19);
        assert_eq!(
            time.as_nanos(),
            (12 * 60 * 60 + 56 * 60 + 19) * 1_000_000_000
        );
        let (_, time) = parse_duration_hms("125619.5,").unwrap();
        assert_eq!(time.as_hours(), 12);
        assert_eq!(time.as_mins(), 12 * 60 + 56);
        assert_eq!(time.as_secs(), 12 * 60 * 60 + 56 * 60 + 19);
        assert_eq!(
            time.as_nanos(),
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
        assert_eq!(parse_duration_hms("1256-1,"), Err(map_res("1256-1,")));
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
        assert_eq!(date, Date::new(1983, 2, 18).expect("invalid date"));

        let (_, date) = parse_date("180299").unwrap();
        assert_eq!(date, Date::new(1999, 2, 18).expect("invalid date"));

        let (_, date) = parse_date("311200").unwrap();
        assert_eq!(date, Date::new(2000, 12, 31).expect("invalid date"));

        let (_, date) = parse_date("311282").unwrap();
        assert_eq!(date, Date::new(2082, 12, 31).expect("invalid date"));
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
            Ok(("", (90.0, 11. + 31.324 / 60.)))
        );
        assert!(do_parse_lat_lon("9000.001,N,01131.324,E").is_err());
        // longitude exactly 180 is valid, but nothing beyond it
        assert_eq!(
            do_parse_lat_lon("4807.038,N,18000.000,W"),
            Ok(("", (48. + 7.038 / 60., -180.0)))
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
        assert_relative_eq!(res.unwrap(), 12.0);
        let (_, res) = parse_magnetic_variation("12,W").unwrap();
        assert_relative_eq!(res.unwrap(), -12.0);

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
            Ok(("", Some((48. + 7.038 / 60., 11. + 31.324 / 60.))))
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
            Ok(("", Some((12. + 34.567 / 60., -(98. + 46.543 / 60.)))))
        );

        let lat_lon = parse_lat_lon("0000.000,S,00000.000,E");
        assert_eq!(lat_lon, Ok(("", Some((-0.0, 0.0)))));

        let lat_lon = parse_lat_lon("1234.567,S,09846.543,E");
        assert_eq!(
            lat_lon,
            Ok(("", Some((-(12. + 34.567 / 60.), 98. + 46.543 / 60.))))
        );

        let lat_lon = parse_lat_lon("1234.567,S,09846.543,E");
        assert_eq!(
            lat_lon,
            Ok(("", Some((-(12. + 34.567 / 60.), 98. + 46.543 / 60.))))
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
