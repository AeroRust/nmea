use jiff::ZonedDateTime;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{Offset, TimeZone};
use nom::{
    IResult, Parser as _,
    bytes::complete::take,
    character::complete::char,
    combinator::{map_res, opt},
};

use crate::{Error, SentenceType, parse::NmeaSentence, sentences::utils::parse_hms};

use super::utils::{parse_num, parse_number_in_range};

/// ZDA - Time & Date - UTC, day, month, year and local time zone
///
/// <https://gpsd.gitlab.io/gpsd/NMEA.html#_zda_time_date_utc_day_month_year_and_local_time_zone>
///
/// ```text
///        1         2  3  4    5  6  7
///        |         |  |  |    |  |  |
/// $--ZDA,hhmmss.ss,xx,xx,xxxx,xx,xx*hh<CR><LF>
/// ```
///
/// 1. UTC time (hours, minutes, seconds, may have fractional subseconds)
/// 2. Day, 01 to 31
/// 3. Month, 01 to 12
/// 4. Year (4 digits)
/// 5. Local zone description, 00 to +- 13 hours
/// 6. Local zone minutes description, 00 to 59, apply same sign as local hours
/// 7. Checksum
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdaData {
    pub utc_time: Option<Time>,
    pub day: Option<u8>,
    pub month: Option<u8>,
    pub year: Option<u16>,
    pub local_zone_hours: Option<i8>,
    pub local_zone_minutes: Option<i8>,
}

impl ZdaData {
    /// Get UTC date by `day`, `month` and `year` fields.
    /// Returns `None` if any field is `None`.
    pub fn utc_date(&self) -> Option<Date> {
        if let Some(((day, month), year)) = self.day.zip(self.month).zip(self.year) {
            Date::new(
                i16::try_from(year).ok()?,
                i8::try_from(month).ok()?,
                i8::try_from(day).ok()?,
            )
            .ok()
        } else {
            None
        }
    }

    /// Get UTC date time by `utc_time`, `day`, `month`, and `year` fields.
    /// Returns `None` if any field is `None`.
    pub fn utc_date_time(&self) -> Option<DateTime> {
        self.utc_time.and_then(|utc_time| {
            self.utc_date()
                .map(|utc_date| DateTime::from_parts(utc_date, utc_time))
        })
    }

    /// Get `jiff::tz::Offset` by `local_zone_hours` and `local_zone_minutes` fields.
    /// Return `Some` if either `local_zone_hours` or `local_zone_minutes` is `Some`.
    pub fn offset(&self) -> Option<Offset> {
        let hours = self.local_zone_hours.map(i32::from);
        let minutes = self.local_zone_minutes.map(i32::from);
        match (hours, minutes) {
            (Some(h), Some(m)) => Offset::from_seconds(((h * 60) + m) * 60).ok(),
            (Some(h), None) => Offset::from_seconds(h * 60 * 60).ok(),
            (None, Some(m)) => Offset::from_seconds(m * 60).ok(),
            (None, None) => None,
        }
    }

    /// Calculate the local datetime with its fixed UTC offset.
    ///
    /// Returns a fixed-offset [`ZonedDateTime`], retaining the local civil
    /// date/time and the UTC offset without requiring a time zone database or
    /// allocator. Returns `None` if any field is `None` or out of range.
    pub fn local_date_time(&self) -> Option<ZonedDateTime> {
        self.utc_date_time()
            .zip(self.offset())
            .and_then(|(date_time, offset)| {
                date_time.to_zoned_datetime(TimeZone::fixed(offset)).ok()
            })
    }
}

/// # Parse ZDA message
///
/// From gpsd/driver_nmea0183.c
///
/// ```text
/// $GPZDA,160012.71,11,03,2004,-1,00*7D
/// ```
///
/// 1) UTC time (hours, minutes, seconds, may have fractional subsecond)
/// 2) Day, 01 to 31
/// 3) Month, 01 to 12
/// 4) Year (4 digits)
/// 5) Local zone description, 00 to +- 13 hours
/// 6) Local zone minutes description, apply same sign as local hours
/// 7) Checksum
///
/// Note: some devices, like the u-blox ANTARIS 4h, are known to ship ZDAs
/// with some fields blank under poorly-understood circumstances (probably
/// when they don't have satellite lock yet).
pub fn parse_zda(sentence: NmeaSentence<'_>) -> Result<ZdaData, Error<'_>> {
    if sentence.message_id != SentenceType::ZDA {
        Err(Error::WrongSentenceHeader {
            expected: SentenceType::ZDA,
            found: sentence.message_id,
        })
    } else {
        Ok(do_parse_zda(sentence.data)?.1)
    }
}

fn do_parse_zda(i: &str) -> IResult<&str, ZdaData> {
    let mut comma = char(',');
    let (i, utc_time) = opt(parse_hms).parse(i)?;
    let (i, _) = comma(i)?;
    let (i, day) = opt(|i| parse_number_in_range::<u8>(i, 1, 31)).parse(i)?;
    let (i, _) = comma(i)?;
    let (i, month) = opt(|i| parse_number_in_range::<u8>(i, 1, 12)).parse(i)?;
    let (i, _) = comma(i)?;
    let (i, year) = opt(map_res(take(4usize), parse_num::<u16>)).parse(i)?;
    let (i, _) = comma(i)?;
    let (i, minus) = opt(char('-')).parse(i)?;
    let signum = minus.map(|_| -1).unwrap_or(1);
    let (i, local_zone_hours) = opt(|i| parse_number_in_range::<i8>(i, 0, 13)).parse(i)?;
    let local_zone_hours = local_zone_hours.map(|z| z * signum);
    let (i, _) = comma(i)?;
    let (i, local_zone_minutes) = opt(|i| parse_number_in_range::<i8>(i, -59, 59)).parse(i)?;
    let local_zone_minutes = local_zone_minutes.map(|m| m * signum);

    Ok((
        i,
        ZdaData {
            utc_time,
            day,
            month,
            year,
            local_zone_hours,
            local_zone_minutes,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_nmea_sentence;

    fn assert_zda_sentence(sentence: &str, checksum: u8, expected: ZdaData) {
        let s = parse_nmea_sentence(sentence).unwrap();
        assert_eq!(s.checksum, s.calc_checksum());
        assert_eq!(s.checksum, checksum);
        let zda_data = parse_zda(s).unwrap();
        assert_eq!(zda_data, expected);
    }

    #[test]
    fn test_parse_zda() {
        assert_zda_sentence(
            "$GPZDA,160012.71,11,03,2004,-1,00*7D",
            0x7d,
            ZdaData {
                utc_time: Some(Time::new(16, 0, 12, 710_000_000).unwrap()),
                day: Some(11),
                month: Some(3),
                year: Some(2004),
                local_zone_hours: Some(-1),
                local_zone_minutes: Some(0),
            },
        );

        assert_zda_sentence(
            "$GPZDA,,,,,,*48",
            0x48,
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: None,
                local_zone_minutes: None,
            },
        );

        assert_zda_sentence(
            "$GPZDA,,,,,-1,5*61",
            0x61,
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: Some(-1),
                local_zone_minutes: Some(-5),
            },
        );

        assert_zda_sentence(
            "$GPZDA,,,,,,21*4B",
            0x4b,
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: None,
                local_zone_minutes: Some(21),
            },
        );
    }

    #[test]
    fn test_wrong_sentence() {
        let invalid_aam_sentence = NmeaSentence {
            message_id: SentenceType::AAM,
            data: "",
            talker_id: "GP",
            checksum: 0,
        };
        assert_eq!(
            Err(Error::WrongSentenceHeader {
                expected: SentenceType::ZDA,
                found: SentenceType::AAM
            }),
            parse_zda(invalid_aam_sentence)
        );
    }

    #[test]
    fn test_parse_zda_datetime() {
        let s = parse_nmea_sentence("$GPZDA,160012.71,11,03,2004,-1,00*7D").unwrap();
        assert_eq!(s.checksum, s.calc_checksum());
        assert_eq!(s.checksum, 0x7d);
        let zda_data = parse_zda(s).unwrap();
        let expected_datetime = DateTime::from_parts(
            Date::new(2004, 3, 11).unwrap(),
            Time::new(16, 0, 12, 710_000_000).unwrap(),
        );
        let expected_offset = Offset::from_seconds(-60 * 60).unwrap();
        assert_eq!(zda_data.utc_date(), Some(Date::new(2004, 3, 11).unwrap()));
        assert_eq!(zda_data.utc_date_time(), Some(expected_datetime));
        assert_eq!(zda_data.offset(), Some(expected_offset));
        let local_datetime = zda_data.local_date_time().unwrap();
        assert_eq!(local_datetime.datetime(), expected_datetime);
        assert_eq!(local_datetime.offset(), expected_offset);

        assert_eq!(
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: None,
                local_zone_minutes: None,
            }
            .utc_date(),
            None,
        );

        assert_eq!(
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: None,
                local_zone_minutes: None,
            }
            .offset(),
            None
        );
        assert_eq!(
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: Some(9),
                local_zone_minutes: None,
            }
            .offset(),
            Some(Offset::from_seconds(9 * 60 * 60).unwrap()),
        );
        assert_eq!(
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: None,
                local_zone_minutes: Some(20),
            }
            .offset(),
            Some(Offset::from_seconds(20 * 60).unwrap()),
        );
        assert_eq!(
            ZdaData {
                utc_time: None,
                day: None,
                month: None,
                year: None,
                local_zone_hours: Some(9),
                local_zone_minutes: Some(20),
            }
            .offset(),
            Some(Offset::from_seconds((9 * 60 + 20) * 60).unwrap()),
        );
    }
}
