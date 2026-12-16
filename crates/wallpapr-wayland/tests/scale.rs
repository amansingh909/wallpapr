use wallpapr_wayland::buffer_size;

#[test]
fn buffer_size_cases() {
    assert_eq!(buffer_size((1920, 1080), 120), (1920, 1080));
    assert_eq!(buffer_size((1280, 720), 180), (1920, 1080));
    assert_eq!(buffer_size((1366, 768), 150), (1708, 960));
    assert_eq!(buffer_size((0, 0), 120), (1, 1));
}
