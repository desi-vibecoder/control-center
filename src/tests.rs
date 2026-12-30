#[cfg(test)]
mod tests {
    use crate::config::{default_config_toml, parse_color, Config, ControlKind, TriggerEdge};
    use crate::ipc::{IpcCommand, IpcResponse};
    use crate::layout::{compute_layout, hit_test, HitTarget};
    use crate::spring::{rubber_band_value, Spring};
    use crate::state::{AppState, ExpandedCard};

    #[test]
    fn default_config_round_trips_and_validates() {
        let raw = default_config_toml();
        let parsed: Config = toml::from_str(&raw).expect("default config should parse cleanly");
        assert!(parsed.pages.len() >= 4);
        assert_eq!(parsed.layout.columns, 4);
        assert!(parsed.appearance.liquid_glass_tint >= 0.0 && parsed.appearance.liquid_glass_tint <= 1.0);
        assert!(parsed.triggers.edges.contains(&TriggerEdge::TopRight));
    }

    #[test]
    fn examples_parse_cleanly() {
        let desktop = include_str!("../examples/config.toml");
        let parsed_d: Config = toml::from_str(desktop).expect("desktop example should parse");
        assert_eq!(parsed_d.triggers.edges.len(), 3);
        assert!(parsed_d.triggers.edges.contains(&TriggerEdge::TopLeft));
        assert!(parsed_d.triggers.edges.contains(&TriggerEdge::TopCenter));
        assert!(parsed_d.triggers.edges.contains(&TriggerEdge::TopRight));

        let phone = include_str!("../examples/config-iphone-7.toml");
        let parsed_p: Config = toml::from_str(phone).expect("iphone7 example should parse");
        assert!(parsed_p.layout.touch_mode);
        assert!(parsed_p.triggers.show_grabber_pill);
    }

    #[test]
    fn color_parser_supports_hex_and_rgba() {
        let c3 = parse_color("#fff").unwrap();
        assert!((c3[0] - 1.0).abs() < 1e-4 && (c3[3] - 1.0).abs() < 1e-4);

        let c6 = parse_color("#0A84FF").unwrap();
        assert!((c6[0] - 10.0 / 255.0).abs() < 1e-3);
        assert!((c6[2] - 1.0).abs() < 1e-3);

        let c8 = parse_color("#ff000080").unwrap();
        assert!((c8[3] - 128.0 / 255.0).abs() < 1e-3);

        let rgba = parse_color("rgba(255, 128, 0, 0.5)").unwrap();
        assert!((rgba[1] - 128.0 / 255.0).abs() < 1e-3 && (rgba[3] - 0.5).abs() < 1e-3);
        assert!(parse_color("not-a-color").is_none());
    }

    #[test]
    fn spring_converges_and_respects_reduced_motion() {
        let mut s = Spring::new(0.0, 340.0, 30.0);
        s.target = 1.0;
        let mut still = true;
        for _ in 0..240 {
            still = s.step(1.0 / 60.0, false);
            if !still {
                break;
            }
        }
        assert!(!still, "spring should settle within 4 seconds");
        assert!((s.value - 1.0).abs() < 0.002);

        let mut instant = Spring::new(0.0, 300.0, 20.0);
        instant.target = 0.8;
        assert!(!instant.step(0.016, true));
        assert!((instant.value - 0.8).abs() < 1e-6);
    }

    #[test]
    fn rubber_band_clamps_and_stretches() {
        let (v_lo, s_lo) = rubber_band_value(-0.5, 0.6);
        assert_eq!(v_lo, 0.0);
        assert!(s_lo < 0.0 && s_lo > -0.19);

        let (v_hi, s_hi) = rubber_band_value(1.5, 0.6);
        assert_eq!(v_hi, 1.0);
        assert!(s_hi > 0.0 && s_hi < 0.19);

        let (v_mid, s_mid) = rubber_band_value(0.42, 0.6);
        assert!((v_mid - 0.42).abs() < 1e-6);
        assert_eq!(s_mid, 0.0);
    }

    #[test]
    fn layout_and_hit_testing_work_for_desktop_and_phone() {
        let cfg = Config::default();
        let desktop = compute_layout(&cfg, 1280.0, 800.0, 1.0);
        assert!(!desktop.is_phone);
        assert_eq!(desktop.rail.len(), cfg.pages.len());

        let state = AppState::new(&cfg, true, true);
        let first_rail = &desktop.rail[1];
        let (rx, ry) = first_rail.rect.center();
        assert_eq!(hit_test(&desktop, &cfg, &state, rx, ry), HitTarget::RailPage(1));

        // Verify Brightness & Volume tiles exist on page 0
        assert!(desktop.tiles.iter().any(|t| t.control.kind == ControlKind::Brightness && t.page == 0));
        assert!(desktop.tiles.iter().any(|t| t.control.kind == ControlKind::Volume && t.page == 0));

        // Phone layout fills width cleanly
        let phone = compute_layout(&cfg, 430.0, 900.0, 1.0);
        assert!(phone.is_phone);
        assert!(phone.panel.w > 370.0);

        // Expanded connectivity sheet intercepts close & backdrop hits
        let mut exp_state = AppState::new(&cfg, true, true);
        exp_state.set_expanded(Some(ExpandedCard::Connectivity));
        let (cx, cy) = desktop.expanded_close_btn.center();
        assert_eq!(hit_test(&desktop, &cfg, &exp_state, cx, cy), HitTarget::ExpandedClose);
    }

    #[test]
    fn ipc_commands_serialize_cleanly() {
        let cmd = IpcCommand::SetGlass { tint: 0.72 };
        let j = serde_json::to_string(&cmd).unwrap();
        let back: IpcCommand = serde_json::from_str(&j).unwrap();
        match back {
            IpcCommand::SetGlass { tint } => assert!((tint - 0.72).abs() < 1e-4),
            _ => panic!("wrong variant"),
        }

        let resp = IpcResponse {
            ok: true,
            message: "ok".into(),
            status: None,
        };
        assert!(serde_json::to_string(&resp).unwrap().contains("\"ok\":true"));
    }

    #[test]
    fn ios_battery_colors_follow_ios_27_rules() {
        use crate::render::scene::ios_battery_colors;

        // Charging -> System Green
        let (chg, _) = ios_battery_colors(0.15, true, false, 0.20, true);
        assert!(chg[1] > chg[0] && chg[1] > chg[2], "charging should be green");

        // Low power -> System Yellow
        let (lp, _) = ios_battery_colors(0.65, false, true, 0.20, true);
        assert!(lp[0] > 0.9 && lp[1] > 0.7 && lp[2] < 0.2, "low power should be yellow");

        // Low <= 20% -> System Red
        let (low, low_txt) = ios_battery_colors(0.14, false, false, 0.20, true);
        assert!(low[0] > 0.9 && low[1] < 0.4, "low battery should be red");
        assert!(low_txt[0] > 0.9, "low battery text should be white");

        // Normal dark -> bright white bar with dark text; normal light -> dark bar with white text
        let (norm_d, txt_d) = ios_battery_colors(0.86, false, false, 0.20, true);
        assert!(norm_d[0] > 0.9 && txt_d[0] < 0.2);
        let (norm_l, txt_l) = ios_battery_colors(0.86, false, false, 0.20, false);
        assert!(norm_l[0] < 0.2 && txt_l[0] > 0.9);
    }
}
