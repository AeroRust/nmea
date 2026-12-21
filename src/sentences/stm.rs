use jiff::civil::Time;
use nom::{IResult, Parser as _, character::complete::char};

use crate::{
    Error, SentenceType,
    parse::NmeaSentence,
    sentences::{
        float::float32,
        utils::{do_parse_lat_lon, parse_hms},
    },
};

/// PSTMPV - STMicroelectronics Position, Velocity and Covariance
///
/// <https://www.st.com/resource/en/user_manual/dm00567189.pdf>
///
/// ```text
///         1          2          3 4           5 6   7 8   9   10  11  12  13  14  15  16  17  18  19  20  21  22  23
///         |          |          | |           | |   | |   |   |   |   |   |   |   |   |   |   |   |   |   |   |   |
/// $PSTMPV,hhmmss.sss,ddmm.mmmmm,a,dddmm.mmmmm,a,x.x,M,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x,x.x*hh<CR><LF>
/// ```
///
/// 1. UTC time of fix
/// 2. Latitude
/// 3. `N` or `S`
/// 4. Longitude
/// 5. `E` or `W`
/// 6. Altitude above mean sea level
/// 7. `M` = meters
/// 8. Velocity north, m/s
/// 9. Velocity east, m/s
/// 10. Velocity vertical, m/s
/// 11. Position covariance north, meters
/// 12. Position covariance north-east, meters
/// 13. Position covariance north-vertical, meters
/// 14. Position covariance east, meters
/// 15. Position covariance east-vertical, meters
/// 16. Position covariance vertical, meters
/// 17. Velocity covariance north, m/s
/// 18. Velocity covariance north-east, m/s
/// 19. Velocity covariance north-vertical, m/s
/// 20. Velocity covariance east, m/s
/// 21. Velocity covariance east-vertical, m/s
/// 22. Velocity covariance vertical, m/s
/// 23. Checksum
///
/// The covariances are given as the square roots of the covariance matrix values.
///
/// Example: `$PSTMPV,160635.000,4055.10928,N,01416.56027,E,026.96,M,0.2,0.0,0.1,22.6,12.8,5.8,17.2,10.9,18.8,5.5,4.1,1.7,4.6,0.0,2.7*70`
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PstmPvData {
    #[cfg_attr(feature = "defmt", defmt(Debug2Format))]
    pub fix_time: Time,
    pub latitude: f64,
    pub longitude: f64,
    /// Altitude above mean sea level in meters
    pub altitude: f32,
    pub velocity_north: f32,
    pub velocity_east: f32,
    pub velocity_vertical: f32,
    pub position_cov_north: f32,
    pub position_cov_north_east: f32,
    pub position_cov_north_vertical: f32,
    pub position_cov_east: f32,
    pub position_cov_east_vertical: f32,
    pub position_cov_vertical: f32,
    pub velocity_cov_north: f32,
    pub velocity_cov_north_east: f32,
    pub velocity_cov_north_vertical: f32,
    pub velocity_cov_east: f32,
    pub velocity_cov_east_vertical: f32,
    pub velocity_cov_vertical: f32,
}

fn do_parse_pstm_pv(i: &str) -> IResult<&str, PstmPvData> {
    let (i, fix_time) = parse_hms(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, (latitude, longitude)) = do_parse_lat_lon(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, altitude) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, _) = char('M').parse(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_north) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_east) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_north) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_north_east) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_north_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_east) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_east_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, position_cov_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_north) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_north_east) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_north_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_east) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_east_vertical) = float32(i)?;
    let (i, _) = char(',').parse(i)?;
    let (i, velocity_cov_vertical) = float32(i)?;

    Ok((
        i,
        PstmPvData {
            fix_time,
            latitude,
            longitude,
            altitude,
            velocity_north,
            velocity_east,
            velocity_vertical,
            position_cov_north,
            position_cov_north_east,
            position_cov_north_vertical,
            position_cov_east,
            position_cov_east_vertical,
            position_cov_vertical,
            velocity_cov_north,
            velocity_cov_north_east,
            velocity_cov_north_vertical,
            velocity_cov_east,
            velocity_cov_east_vertical,
            velocity_cov_vertical,
        },
    ))
}

/// # Parse PSTMPV message
///
/// Example:
///
/// `$PSTMPV,160635.000,4055.10928,N,01416.56027,E,026.96,M,0.2,0.0,0.1,22.6,12.8,5.8,17.2,10.9,18.8,5.5,4.1,1.7,4.6,0.0,2.7*70`
pub fn parse_pstm_pv(sentence: NmeaSentence<'_>) -> Result<PstmPvData, Error<'_>> {
    if sentence.message_id != SentenceType::PV {
        Err(Error::WrongSentenceHeader {
            expected: SentenceType::PV,
            found: sentence.message_id,
        })
    } else if sentence.talker_id != "PSTM" {
        Err(Error::UnknownTalkerId {
            expected: "PSTM",
            found: sentence.talker_id,
        })
    } else {
        Ok(do_parse_pstm_pv(sentence.data)?.1)
    }
}

#[cfg(test)]
mod tests {
    use approx::assert_relative_eq;

    use super::*;
    use crate::parse::parse_nmea_sentence;

    #[test]
    fn test_parse_pstm_pv() {
        let s = parse_nmea_sentence(
            "$PSTMPV,160635.000,4055.10928,N,01416.56027,E,026.96,M,0.2,0.0,0.1,22.6,12.8,5.8,17.2,10.9,18.8,5.5,4.1,1.7,4.6,0.0,2.7*70",
        )
        .unwrap();
        assert_eq!(s.checksum, s.calc_checksum());
        assert_eq!(s.checksum, 0x70);

        let data = parse_pstm_pv(s).unwrap();
        assert_relative_eq!(data.latitude, 40.0 + 55.10928 / 60.0);
        assert_relative_eq!(data.longitude, 14.0 + 16.56027 / 60.0);
        assert_eq!(
            data,
            PstmPvData {
                fix_time: Time::new(16, 6, 35, 0).unwrap(),
                latitude: data.latitude,
                longitude: data.longitude,
                altitude: 26.96,
                velocity_north: 0.2,
                velocity_east: 0.0,
                velocity_vertical: 0.1,
                position_cov_north: 22.6,
                position_cov_north_east: 12.8,
                position_cov_north_vertical: 5.8,
                position_cov_east: 17.2,
                position_cov_east_vertical: 10.9,
                position_cov_vertical: 18.8,
                velocity_cov_north: 5.5,
                velocity_cov_north_east: 4.1,
                velocity_cov_north_vertical: 1.7,
                velocity_cov_east: 4.6,
                velocity_cov_east_vertical: 0.0,
                velocity_cov_vertical: 2.7,
            }
        );
    }
}
