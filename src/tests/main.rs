use crate::Mode;

#[test]
fn only_stdio_is_a_known_argument() {
    let mode = |args: &[&str]| {
        Mode::from_args(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(mode(&[]).unwrap(), Mode::Http);
    assert_eq!(mode(&["--stdio"]).unwrap(), Mode::Stdio);
    for args in [&["--http"][..], &["--stdio", "x"]] {
        assert!(mode(args).unwrap_err().to_string().contains("--stdio"));
    }
}
