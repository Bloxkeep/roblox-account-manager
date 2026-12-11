// The worker's own pieces against what the JavaScript bot gives (node, the same inputs).
#[test]
fn gateway_pieces() {
    assert_eq!(crate::entry::games_key(), "1s1007a");
    let names = ["[🌌] Ride A Pet", "【UPD】 Blox Fruits ⚔️", "「x」 (y) z", "🔥🔥", "  a   b  "];
    let want = ["Ride A Pet", "UPD Blox Fruits", "x y z", "🔥🔥", "a b"];
    for (n, w) in names.iter().zip(want) {
        assert_eq!(crate::gateway::online::game_name(n), w, "{n}");
    }
    for (n, w) in [("ideas", true), ("IDEA", true), ("my-ideas", true), ("ideasx", false), ("idea_s", false), ("Ideas!", true), ("💡ideas", true), ("ideaS", true)] {
        assert_eq!(crate::gateway::community::is_ideas_name(n), w, "{n}");
    }
}
