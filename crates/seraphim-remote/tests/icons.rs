//! `web/icons.svg` holds the app's own Carbon icons, unchanged.

#[test]
fn the_sprite_matches_the_icon_files() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons");
    let sprite = include_str!("../web/icons.svg");
    let mut n = 0;
    for symbol in sprite.split("<symbol id=\"").skip(1) {
        let (name, rest) = symbol.split_once('"').unwrap();
        let drawn = rest
            .split_once('>')
            .unwrap()
            .1
            .split("</symbol>")
            .next()
            .unwrap();
        let file = [
            format!("{root}/carbon/{name}.svg"),
            format!("{root}/{name}.svg"),
        ]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| panic!("no icon file {name}"));
        assert!(file.contains(drawn.trim()), "{name} differs from its file");
        n += 1;
    }
    assert!(n > 20, "{n} icons");
}
