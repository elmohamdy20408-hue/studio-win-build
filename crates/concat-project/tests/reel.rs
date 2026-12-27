//! Reel pacing, checked against numbers: windows of 1.0 s to 1.5 s, a still
//! window cut at one second, and no window past its source.
mod tests {
use concat_project::reel::*;

fn sources(seconds: &[f64]) -> Vec<Source> {
    seconds
        .iter()
        .enumerate()
        .map(|(index, seconds)| Source { id: format!("m{index}"), seconds: *seconds })
        .collect()
}

fn lengths(windows: &[Window], rate: f64) -> Vec<u64> {
    windows.iter().map(|window| (window.seconds * rate).round() as u64).collect()
}

#[test]
fn a_still_window_is_exactly_one_second_and_a_moving_one_reaches_one_and_a_half() {
    assert_eq!(window_seconds(0.0), SHORTEST);
    assert_eq!(window_seconds(STILL), SHORTEST);
    assert_eq!(window_seconds(MOVING), LONGEST);
    assert_eq!(window_seconds(255.0), LONGEST);
    let middle = window_seconds((STILL + MOVING) / 2.0);
    assert!((SHORTEST..LONGEST).contains(&middle), "between the two: {middle}");
}

#[test]
fn every_window_of_a_still_take_is_one_second() {
    let plan = plan(&sources(&[20.0]), 10.0, 30.0, |_, _| 0.0).expect("plans");
    assert_eq!(plan.len(), 10);
    for window in &plan {
        assert_eq!(window.seconds, 1.0);
    }
    assert_eq!(lengths(&plan, 30.0), vec![30; 10]);
}

#[test]
fn every_window_of_a_moving_take_is_one_and_a_half() {
    let plan = plan(&sources(&[20.0]), 9.0, 30.0, |_, _| MOVING).expect("plans");
    assert_eq!(plan.len(), 6);
    for window in &plan {
        assert_eq!(window.seconds, 1.5);
    }
}

#[test]
fn no_window_is_shorter_than_a_second_or_longer_than_one_and_a_half_at_any_rate() {
    for rate in [23.976, 24.0, 25.0, 29.97, 30.0, 50.0, 59.94, 60.0] {
        let plan = plan(&sources(&[60.0]), 20.0, rate, |_, start| {
            // A picture that gets busier as it goes.
            (start * 3.0).min(MOVING)
        })
        .expect("plans");
        for window in &plan {
            // A frame of slack at the bottom: at 23.976 fps a second is not
            // a whole number of frames, and the nearest one is 1.001 s.
            let floor = SHORTEST - 1.0 / rate;
            assert!(
                (floor..=LONGEST).contains(&window.seconds),
                "at {rate} fps a window of {} s is outside the two lengths",
                window.seconds
            );
            assert!(
                window.seconds <= LONGEST,
                "at {rate} fps a window of {} s is past one and a half seconds",
                window.seconds
            );
            let frames = window.seconds * rate;
            assert!(
                (frames - frames.round()).abs() < 1e-6,
                "at {rate} fps a window of {} s is not whole frames",
                window.seconds
            );
        }
    }
}

#[test]
fn a_source_with_less_than_a_second_left_is_passed_over() {
    // Under a second of picture and a reel that wants more: the second
    // source is the only one that can be cut from.
    let plan = plan(&sources(&[0.9, 6.0]), 3.0, 30.0, |_, _| 0.0).expect("plans");
    assert!(!plan.is_empty());
    for window in &plan {
        assert_eq!(window.source, 1, "the short source is passed over");
    }
}

#[test]
fn a_reel_of_several_sources_takes_them_in_turn() {
    let plan = plan(&sources(&[5.0, 5.0, 5.0]), 4.0, 30.0, |_, _| 0.0).expect("plans");
    let order: Vec<usize> = plan.iter().map(|window| window.source).collect();
    assert_eq!(order, vec![0, 1, 2, 0]);
}

#[test]
fn a_window_never_runs_past_the_end_of_its_source() {
    // 2.2 s of picture: a moving take would ask for 1.5 s twice, and the
    // second window has only 0.7 s left.
    let plan = plan(&sources(&[2.2]), 10.0, 30.0, |_, _| MOVING).expect("plans");
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].seconds, 1.5);
    assert!(plan[0].start + plan[0].seconds <= 2.2);
}

#[test]
fn a_reel_that_asks_for_nothing_or_has_no_sources_is_refused() {
    assert_eq!(plan(&[], 10.0, 30.0, |_, _| 0.0), Err(Error::NoSources));
    assert_eq!(plan(&sources(&[5.0]), 0.0, 30.0, |_, _| 0.0), Err(Error::Length));
    assert_eq!(plan(&sources(&[5.0]), 5.0, 0.0, |_, _| 0.0), Err(Error::Rate));
}
}

