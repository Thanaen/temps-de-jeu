use super::*;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn the_agent_arguments_read_back() {
    let icon = Rect {
        x: -1290.5,
        y: 1044.,
        width: 24.,
        height: 24.,
    };
    for anchor in [
        Anchor::Desktop(icon),
        Anchor::OnDisplay {
            display: 69_733_378,
            icon,
        },
    ] {
        for playing in [false, true] {
            let sent = PopoverArgs {
                anchor: Some(anchor),
                playing,
            };
            assert_eq!(PopoverArgs::parse(&sent.to_args()), Some(sent));
        }
    }
    let bare = PopoverArgs::default();
    assert_eq!(bare.to_args(), [POPOVER_ARG]);
    assert_eq!(PopoverArgs::parse(&bare.to_args()), Some(bare));
}

#[test]
fn without_the_flag_it_is_not_the_popover() {
    assert_eq!(PopoverArgs::parse(&strings(&["--agent"])), None);
    assert_eq!(PopoverArgs::parse(&[]), None);
}

#[test]
fn an_unreadable_value_is_dropped() {
    for anchor in [
        "",
        "1,2,3",
        "1,2,3,4,5",
        "a,b,c,d",
        "1,2,-3,4",
        "NaN,0,1,1",
        "inf,0,1,1",
    ] {
        let args = PopoverArgs::parse(&strings(&["--popover", "--anchor", anchor])).unwrap();
        assert_eq!(args.anchor, None, "{anchor:?}");
    }
    for args in [
        ["--popover", "--display", "écran", "--anchor", "1,2,3,4"],
        ["--popover", "--display", "7", "--anchor", "1,2"],
        ["--popover", "--display", "7", "--display", "7"],
    ] {
        let args = PopoverArgs::parse(&strings(&args)).unwrap();
        assert_eq!(args, PopoverArgs::default(), "{args:?}");
    }
}
