use super::*;

const A: u8 = 0x1e;

fn open() -> Input {
    let mut input = Input::default();
    input.open();
    input
}

fn sent(input: &mut Input) -> Vec<FastPathInputEvent> {
    let mut events = Vec::new();
    loop {
        let batch = input.next_batch();
        if batch.is_empty() {
            return events;
        }
        events.extend(batch);
    }
}

fn key(flags: KeyboardFlags, scancode: u8) -> FastPathInputEvent {
    FastPathInputEvent::KeyboardEvent(flags, scancode)
}

#[test]
fn auto_repeat_never_releases_the_key() {
    let mut input = open();
    for pressed in [true, true, true, false] {
        input.key(A, false, false, pressed);
    }
    let (press, release) = (KeyboardFlags::empty(), KeyboardFlags::RELEASE);
    assert_eq!(
        sent(&mut input),
        [key(press, A), key(press, A), key(press, A), key(release, A)]
    );
}

#[test]
fn losing_the_focus_releases_everything_held() {
    let mut input = open();
    input.key(A, false, false, true);
    input.key(0x5b, true, false, true);
    // Pause
    input.key(0x1d, false, true, true);
    input.mouse_button(MouseButton::Left, true, 5, 6);
    sent(&mut input);

    input.release_all();
    let released = sent(&mut input);
    assert_eq!(released.len(), 4);
    assert!(released.contains(&key(KeyboardFlags::RELEASE, A)));
    assert!(released.contains(&key(KeyboardFlags::RELEASE | KeyboardFlags::EXTENDED, 0x5b)));
    assert!(released.contains(&key(KeyboardFlags::RELEASE | KeyboardFlags::EXTENDED1, 0x1d)));
    input.release_all();
    assert!(sent(&mut input).is_empty());
}

#[test]
fn a_full_queue_loses_presses_but_no_release() {
    let mut input = open();
    input.key(A, false, false, true);
    for _ in 0..2 * CAPACITY {
        input.wheel(120, false, 0, 0);
    }
    // Lost, and so is its release, which has nothing to undo.
    input.key(0x30, false, false, true);
    input.key(0x30, false, false, false);
    input.key(A, false, false, false);

    let events = sent(&mut input);
    assert_eq!(events.len(), CAPACITY + 1);
    assert_eq!(events.last(), Some(&key(KeyboardFlags::RELEASE, A)));
}

#[test]
fn only_the_last_of_successive_moves_is_sent() {
    let mut input = open();
    for x in 0..100 {
        input.mouse_move(x, 7);
    }
    input.key(A, false, false, true);
    input.mouse_move(200, 8);
    let events = sent(&mut input);
    assert_eq!(events.len(), 3);
    assert!(matches!(&events[0], FastPathInputEvent::MouseEvent(mouse) if mouse.x_position == 99));
    assert!(matches!(&events[2], FastPathInputEvent::MouseEvent(mouse) if mouse.x_position == 200));
}

#[test]
fn a_click_and_the_wheel_carry_their_position() {
    let mut input = open();
    input.mouse_button(MouseButton::Right, true, 11, 12);
    input.wheel(-600, false, 13, 14);
    let events = sent(&mut input);
    let mice: Vec<_> = events
        .iter()
        .map(|event| match event {
            FastPathInputEvent::MouseEvent(mouse) => mouse,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!((mice[0].x_position, mice[0].y_position), (11, 12));
    let turned: i16 = mice[1..].iter().map(|mouse| mouse.number_of_wheel_rotation_units).sum();
    assert_eq!(turned, -600);
}

#[test]
fn ctrl_alt_del_ends_with_everything_released() {
    let mut input = open();
    input.key(0x1d, false, false, true);
    input.ctrl_alt_del();
    let events = sent(&mut input);
    assert_eq!(events.len(), 8);
    assert_eq!(events[4], key(KeyboardFlags::EXTENDED, 0x53));
    input.release_all();
    assert!(sent(&mut input).is_empty());
}

#[test]
fn input_waits_for_a_session() {
    let mut input = Input::default();
    input.key(A, false, false, true);
    input.mouse_move(1, 1);
    assert!(sent(&mut input).is_empty());

    input.open();
    assert!(sent(&mut input).is_empty());
    input.key(A, false, false, true);
    sent(&mut input);

    // The connection is lost with a key down: it is up when the connection comes back.
    input.close();
    input.key(A, false, false, false);
    assert!(sent(&mut input).is_empty());
    input.open();
    assert_eq!(sent(&mut input), [key(KeyboardFlags::RELEASE, A)]);
}
