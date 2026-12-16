use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};

use nmea::{Decimal, Error};
use nom::{
    IResult, Parser as _, bytes::complete::*, character::complete::*, combinator::*,
    sequence::preceded,
};

#[allow(dead_code)]
struct MockBodData<'a> {
    bearing_true: Option<Decimal>,
    bearing_magnetic: Option<Decimal>,
    to_waypoint: Option<&'a str>,
    from_waypoint: Option<&'a str>,
}

fn decimal(input: &str) -> IResult<&str, Decimal> {
    let at = input.bytes().position(|b| b == b',').unwrap_or(input.len());
    let value = input[..at].parse().map_err(|_| {
        nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Float))
    })?;
    Ok((&input[at..], value))
}

static BOD_SENTENCE: &str = "097.0,T,103.2,M,POINTB,POINTA";
fn parsing_combinators_benchmark(c: &mut Criterion) {
    /*
    This benchmark was created to compare parsing strategies for handling commas during
    parsing of sentences.
     */
    let mut bench_group = c.benchmark_group("comma-separated parsing");

    bench_group.bench_function("let (i, ...) = preceded(char(','), ...).parse(i)?", |b| {
        b.iter(|| {
            _ = parse_bod_with_preceded(black_box(BOD_SENTENCE)).unwrap();
        })
    });

    bench_group.bench_function("let (i, _) = char(',').parse(i)?", |b| {
        b.iter(|| {
            _ = parse_bod_discard_comma(black_box(BOD_SENTENCE)).unwrap();
        })
    });

    let test_2 = "something,another";

    bench_group.bench_function("lite bench: preceded(char(','),...)", |b| {
        b.iter(|| {
            let (i, something) = take_until::<_, _, ()>(",")(test_2).unwrap();
            let (_, another) = preceded(char::<_, ()>(','), rest).parse(i).unwrap();
            black_box((something, another))
        })
    });

    bench_group.bench_function("lite bench: char(',')", |b| {
        b.iter(|| {
            let (i, something) = take_until::<_, _, ()>(",")(test_2).unwrap();
            let (i, _) = char::<_, ()>(',').parse(i).unwrap();
            let (_, another) = rest::<_, ()>(i).unwrap();
            black_box((something, another))
        })
    });
}

fn parse_bod_discard_comma(i: &str) -> Result<MockBodData<'_>, Error<'_>> {
    // 1. Bearing Degrees, True
    let (i, bearing_true) = opt(decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 2. T = True
    let (i, _) = char('T').parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 3. Bearing Degrees, Magnetic
    let (i, bearing_magnetic) = opt(decimal).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 4. M = Magnetic
    let (i, _) = char('M').parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 5. Destination Waypoint
    let (i, to_waypoint) = opt(is_not(",*")).parse(i)?;
    let (i, _) = char(',').parse(i)?;

    // 6. origin Waypoint
    let from_waypoint = opt(is_not("*")).parse(i)?.1;

    // 7. Checksum

    Ok(MockBodData {
        bearing_true,
        bearing_magnetic,
        to_waypoint,
        from_waypoint,
    })
}

fn parse_bod_with_preceded(i: &str) -> Result<MockBodData<'_>, Error<'_>> {
    // 1. Bearing Degrees, True
    let (i, bearing_true) = opt(decimal).parse(i)?;

    // 2. T = True
    let (i, _) = preceded(char(','), char('T')).parse(i)?;

    // 3. Bearing Degrees, Magnetic
    let (i, bearing_magnetic) = preceded(char(','), opt(decimal)).parse(i)?;

    // 4. M = Magnetic
    let (i, _) = preceded(char(','), char('M')).parse(i)?;

    // 5. Destination Waypoint
    let (i, to_waypoint) = preceded(char(','), opt(is_not(",*"))).parse(i)?;

    // 6. origin Waypoint
    let from_waypoint = opt(preceded(char(','), is_not("*"))).parse(i)?.1;

    // 7. Checksum

    Ok(MockBodData {
        bearing_true,
        bearing_magnetic,
        to_waypoint,
        from_waypoint,
    })
}

criterion_group!(benches, parsing_combinators_benchmark);
criterion_main!(benches);
