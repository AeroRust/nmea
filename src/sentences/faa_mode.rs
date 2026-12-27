use nom::{IResult, Parser as _, character::complete::anychar, combinator::opt};

use super::{FixType, nom_parse_failure};

/// Number of mode indicators stored in addition to GPS and GLONASS.
///
/// NMEA 4.11 defines four more (Galileo, BDS, QZSS and NavIC), the rest is
/// reserved for future constellations.
const MAX_OTHER_SYS_STATES: usize = 6;

/// FAA modes of a multi GNSS sentence, one per constellation:
/// GPS, GLONASS, Galileo, BDS, QZSS, NavIC (IRNSS)
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaaModes {
    sys_state0: FaaMode,
    sys_state1: Option<FaaMode>,
    #[cfg_attr(feature = "serde", serde(default))]
    other_sys_states: [Option<FaaMode>; MAX_OTHER_SYS_STATES],
}

impl From<FaaModes> for FixType {
    fn from(modes: FaaModes) -> Self {
        let fix_type: FixType = modes.sys_state0.into();
        if fix_type.is_valid() {
            return fix_type;
        }
        core::iter::once(modes.sys_state1)
            .chain(modes.other_sys_states)
            .flatten()
            .map(FixType::from)
            .find(|fix_type| fix_type.is_valid())
            .unwrap_or(fix_type)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaaMode {
    /// A - Autonomous mode
    Autonomous,
    /// C - Quectel Querk, "Caution"
    Caution,
    /// D - Differential Mode
    Differential,
    /// E - Estimated (dead-reckoning) mode
    Estimated,
    /// F - RTK Float mode
    FloatRtk,
    /// M - Manual Input Mode
    Manual,
    /// N - Data Not Valid
    DataNotValid,
    /// P - Precise (4.00 and later)
    ///
    /// Sort of DGPS, NMEA 4+
    Precise,
    /// R - RTK Integer mode
    FixedRtk,
    /// S - Simulated Mode
    Simulator,
    /// U - Quectel Querk, "Unsafe"
    Unsafe,
}

impl From<FaaMode> for FixType {
    fn from(mode: FaaMode) -> Self {
        match mode {
            FaaMode::Autonomous => FixType::Gps,
            FaaMode::Caution => FixType::Invalid,
            FaaMode::Differential => FixType::DGps,
            FaaMode::Estimated => FixType::Estimated,
            FaaMode::FloatRtk => FixType::FloatRtk,
            FaaMode::DataNotValid => FixType::Invalid,
            FaaMode::Precise => FixType::DGps,
            FaaMode::FixedRtk => FixType::Rtk,
            FaaMode::Manual => FixType::Manual,
            FaaMode::Simulator => FixType::Simulation,
            FaaMode::Unsafe => FixType::Invalid,
        }
    }
}

pub(crate) fn parse_faa_modes(i: &str) -> IResult<&str, FaaModes> {
    let (rest, sym) = anychar(i)?;

    let mut ret = FaaModes {
        sys_state0: parse_faa_mode(sym).ok_or_else(|| nom_parse_failure(i))?,
        sys_state1: None,
        other_sys_states: [None; MAX_OTHER_SYS_STATES],
    };

    let mut i = rest;
    for sys_state in core::iter::once(&mut ret.sys_state1).chain(&mut ret.other_sys_states) {
        let (rest, sym) = opt(anychar).parse(i)?;
        let Some(sym) = sym else {
            return Ok((rest, ret));
        };
        *sys_state = Some(parse_faa_mode(sym).ok_or_else(|| nom_parse_failure(i))?);
        i = rest;
    }

    if i.is_empty() {
        Ok((i, ret))
    } else {
        Err(nom_parse_failure(i))
    }
}

pub(crate) fn parse_faa_mode(value: char) -> Option<FaaMode> {
    match value {
        'A' => Some(FaaMode::Autonomous),
        'C' => Some(FaaMode::Caution),
        'D' => Some(FaaMode::Differential),
        'E' => Some(FaaMode::Estimated),
        'F' => Some(FaaMode::FloatRtk),
        'N' => Some(FaaMode::DataNotValid),
        'P' => Some(FaaMode::Precise),
        'R' => Some(FaaMode::FixedRtk),
        'M' => Some(FaaMode::Manual),
        'S' => Some(FaaMode::Simulator),
        'U' => Some(FaaMode::Unsafe),
        _ => None,
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_parse_faa_modes() {
        assert_eq!(
            nom::Err::Error(nom::error::Error::new("", nom::error::ErrorKind::Eof)),
            parse_faa_modes("").unwrap_err(),
            "Should return a Digit error on empty string"
        );
        assert_eq!(
            (
                "",
                FaaModes {
                    sys_state0: FaaMode::Autonomous,
                    sys_state1: None,
                    other_sys_states: [None; MAX_OTHER_SYS_STATES],
                }
            ),
            parse_faa_modes("A").unwrap()
        );

        assert_eq!(
            (
                "",
                FaaModes {
                    sys_state0: FaaMode::DataNotValid,
                    sys_state1: Some(FaaMode::Autonomous),
                    other_sys_states: [None; MAX_OTHER_SYS_STATES],
                }
            ),
            parse_faa_modes("NA").unwrap()
        );
        assert_eq!(
            (
                "",
                FaaModes {
                    sys_state0: FaaMode::FixedRtk,
                    sys_state1: Some(FaaMode::FloatRtk),
                    other_sys_states: [
                        Some(FaaMode::DataNotValid),
                        Some(FaaMode::Autonomous),
                        None,
                        None,
                        None,
                        None,
                    ],
                }
            ),
            parse_faa_modes("RFNA").unwrap()
        );
        assert!(parse_faa_modes("NNNNNNNN").is_ok());
        assert!(parse_faa_modes("NNNNNNNNN").is_err(), "Too many modes");
        assert!(parse_faa_modes("NNX").is_err(), "Unknown mode");
    }

    #[test]
    fn test_fix_type_from_any_constellation() {
        for (modes, expected) in [
            ("NNNNNN", FixType::Invalid),
            ("AANN", FixType::Gps),
            ("NNRN", FixType::Rtk),
            ("NNNNND", FixType::DGps),
        ] {
            let (_, faa_modes) = parse_faa_modes(modes).unwrap();
            assert_eq!(expected, FixType::from(faa_modes), "{modes}");
        }
    }
}
