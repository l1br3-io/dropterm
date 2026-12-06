use super::*;
// --- the paste entry (paste-image spec, PI-2) ---

#[test]
fn a_pasted_image_places_at_the_origin_like_an_osc_placement() {
    let mut terminal = image_terminal();
    // 64×32 keeps the default (auto/auto) sizing above one cell for
    // any live cell shape; the origin cell carries the fresh id and
    // the store holds the decoded pixels — the OSC placement pins,
    // reached without an OSC.
    terminal.place_pasted_image(&png_bytes(64, 32));
    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    assert_eq!(
        terminal
            .images
            .lock()
            .unwrap()
            .get(1)
            .map(image::RgbaImage::dimensions),
        Some((64, 32))
    );
}

#[test]
fn an_over_cap_pasted_payload_leaves_the_store_and_grid_untouched() {
    let mut terminal = image_terminal();
    let oversized = vec![0u8; super::IMAGE_PAYLOAD_CAP + 1];
    terminal.place_pasted_image(&oversized);
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(
        terminal.images.lock().unwrap().get(1).is_none(),
        "nothing entered the store"
    );
}

#[test]
fn an_undecodable_pasted_payload_places_nothing() {
    let mut terminal = image_terminal();
    terminal.place_pasted_image(b"not a png at all");
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(
        terminal.images.lock().unwrap().get(1).is_none(),
        "nothing entered the store"
    );
}

#[test]
fn a_killswitched_engine_renders_no_pasted_image() {
    let mut terminal = image_terminal();
    terminal.images_enabled = false;
    terminal.place_pasted_image(&png_bytes(64, 32));
    assert!(
        terminal.images.lock().unwrap().get(1).is_none(),
        "nothing entered the store"
    );
}

#[test]
fn a_second_header_aborts_the_first_session() {
    let mut terminal = image_terminal();
    let first = b64(&png_bytes(16, 16));
    let second = b64(&png_bytes(8, 8));
    let mut second_name = b"FilePart=".to_vec();
    second_name.extend_from_slice(&second);

    let header = || {
        vec![
            b"MultipartFile=inline=1".to_vec(),
            b"width=2".to_vec(),
            b"height=2".to_vec(),
            b"preserveAspectRatio=0".to_vec(),
        ]
    };
    terminal.note_inline_image(&header());
    let mut first_part = b"FilePart=".to_vec();
    first_part.extend_from_slice(&first);
    terminal.note_inline_image(&[first_part]);
    // The second header replaces the first session: its part is the
    // only payload left standing.
    terminal.note_inline_image(&header());
    terminal.note_inline_image(&[second_name]);
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);

    assert_eq!(
        terminal
            .images
            .lock()
            .unwrap()
            .get(1)
            .map(image::RgbaImage::dimensions),
        Some((8, 8)),
        "the first session's bytes died with its header"
    );
}

#[test]
fn file_end_without_a_session_is_ignored() {
    let mut terminal = image_terminal();
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn file_part_without_a_session_is_ignored() {
    let mut terminal = image_terminal();
    terminal.note_inline_image(&[b"FilePart=aGVsbG8=".to_vec()]);
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);
    assert_eq!(cell_image(&terminal, 0, 0), None);
}

#[test]
fn a_malformed_part_aborts_the_session_whole() {
    let mut terminal = image_terminal();
    terminal.note_inline_image(&[
        b"MultipartFile=inline=1".to_vec(),
        b"width=2".to_vec(),
        b"height=2".to_vec(),
    ]);
    terminal.note_inline_image(&[b"FilePart=@@@".to_vec()]);
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);

    assert_eq!(cell_image(&terminal, 0, 0), None, "nothing half-places");
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn a_malformed_payload_never_places() {
    let mut terminal = image_terminal();
    let wire = b64(b"not an image at all");
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=1".to_vec(), b"width=4".to_vec(), name]);

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn inline_zero_renders_nothing() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=0".to_vec(), b"width=4".to_vec(), name]);

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn images_enabled_false_makes_the_arm_inert() {
    let mut terminal = image_terminal();
    terminal.images_enabled = false;
    let wire = b64(&png_bytes(8, 8));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=1".to_vec(), b"width=4".to_vec(), name]);

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn an_over_cap_payload_drops_the_session_whole() {
    let mut terminal = image_terminal();
    terminal.note_inline_image(&[b"MultipartFile=inline=1".to_vec()]);
    let huge = vec![b'A'; super::IMAGE_PAYLOAD_CAP + 1];
    let part = format!("FilePart={}", {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(&huge)
    });
    terminal.note_inline_image(&[part.into_bytes()]);
    terminal.note_inline_image(&[b"FileEnd".to_vec()]);

    assert_eq!(
        cell_image(&terminal, 0, 0),
        None,
        "never half-buffered, never placed"
    );
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn an_over_dimension_image_drops_whole() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(super::IMAGE_MAX_DIMENSION + 1, 1));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=1".to_vec(), name]);

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn an_over_allocation_image_drops_whole() {
    let mut terminal = image_terminal();
    // 5000x4000 RGBA decodes to ~80 MiB, past the 64 MiB allocation
    // ceiling; flat color keeps the PNG itself tiny.
    let wire = b64(&png_bytes(5000, 4000));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=1".to_vec(), name]);

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn store_evicts_oldest_under_its_budget() {
    let mut store = super::ImageStore::default();
    let image = || image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
    let budget = 2 * image().len();

    store.insert_with_budget(1, image(), budget);
    store.insert_with_budget(2, image(), budget);
    assert_eq!(store.total_bytes(), budget);

    store.insert_with_budget(3, image(), budget);
    // The oldest id left; the other two stand.
    assert!(store.get(1).is_none(), "evicted ids draw blank");
    assert!(store.get(2).is_some());
    assert!(store.get(3).is_some());
    assert_eq!(store.total_bytes(), budget);
}

#[test]
fn store_never_evicts_the_image_just_inserted() {
    let mut store = super::ImageStore::default();
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
    let len = image.len();

    store.insert_with_budget(1, image, len / 2);
    // Over budget alone, it still stands: the cap is a ceiling, not a
    // denial — decode's own limits keep any single image far under
    // the shipped budget.
    assert!(store.get(1).is_some());
    assert_eq!(store.total_bytes(), len);
}

#[test]
fn kitty_keys_parse_the_subset_and_ignore_unknown_keys() {
    let keys = super::parse_kitty_keys(
        b"a=T,f=100,t=d,s=8,v=8,c=4,r=4,x=1,y=2,o=z,m=1,q=1,i=7,p=3,z=-1,U=1,k=9",
    )
    .expect("every subset key parses");

    assert_eq!(keys.action, Some(b'T'));
    assert_eq!(keys.format, Some(100));
    assert_eq!(keys.transmission, Some(b'd'));
    assert_eq!(keys.width_px, Some(8));
    assert_eq!(keys.height_px, Some(8));
    assert_eq!(keys.cols, Some(4));
    assert_eq!(keys.rows, Some(4));
    assert_eq!(keys.offset_x, Some(1));
    assert_eq!(keys.offset_y, Some(2));
    assert!(keys.compressed);
    assert!(keys.more);
    assert_eq!(keys.quiet, 1);
    assert_eq!(keys.image_id, Some(7));
    assert_eq!(keys.placement_id, Some(3));
    assert_eq!(keys.z, Some(-1));
}

#[test]
fn kitty_keys_drop_malformed_control_whole() {
    // No '=' anywhere, an empty value, an empty key, a multi-char key
    // (kitty keys are single characters), and known keys with values
    // outside their grammar — each drops the sequence whole.
    for control in [
        &b"abcd"[..],
        b"a=",
        b"=3",
        b"ab=1",
        b"f=png",
        b"s=-4",
        b"a=Z",
        b"t=Q",
        b"o=q",
        b"m=2",
        b"q=3",
        b"z=abc",
    ] {
        assert_eq!(super::parse_kitty_keys(control), None, "{control:?}");
    }
}

#[test]
fn kitty_single_shot_png_transmits_and_displays() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=100,c=2,r=2", &png_bytes(8, 8)));

    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
    assert_eq!(cell_image(&terminal, 2, 0), None, "the line below is fresh");
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((8, 8)));
}

#[test]
fn kitty_default_action_transmits_without_display() {
    // `a` absent defaults to transmit-only: the pixels stand in the
    // store, no cell carries them.
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("f=100", &png_bytes(8, 8)));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    let store = terminal.images.lock().unwrap();
    assert!(store.get(1).is_some(), "transmit-only still stores");
}

#[test]
fn kitty_f32_raw_sizes_from_s_and_v() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=32,s=2,v=2,c=2,r=2", &raw_rgba(2, 2)));

    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((2, 2)));
}

#[test]
fn kitty_format_defaults_to_f32() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,s=1,v=1,c=1,r=1", &raw_rgba(1, 1)));

    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    assert_eq!(cell_image(&terminal, 0, 1), None);
}

#[test]
fn kitty_f32_wrong_byte_count_drops_whole() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("f=32,s=2,v=2,c=1,r=1", &raw_rgba(2, 2)[..15]));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_f32_missing_dims_drop_whole() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("f=32,c=1,r=1", &raw_rgba(1, 1)));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_chunked_transmission_assembles_until_m0() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));
    let split = (wire.len() / 2) & !3;
    let (head, tail) = wire.split_at(split);

    terminal.note_apc_payload(&apc_b64(
        "a=T,f=100,c=2,r=2,m=1",
        std::str::from_utf8(head).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64("m=1", std::str::from_utf8(tail).unwrap()));
    terminal.note_apc_payload(&apc("m=0", b""));

    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((8, 8)));
}

#[test]
fn kitty_empty_final_chunk_commits() {
    // The observed chafa shape: a final `m=0` whose payload slice is
    // empty — the commit fires on the marker alone.
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));

    terminal.note_apc_payload(&apc_b64(
        "a=T,f=100,c=1,r=1,m=1",
        std::str::from_utf8(&wire).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64("m=0", ""));

    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((8, 8)));
}

#[test]
fn kitty_interleaved_transmissions_keyed_by_i() {
    let mut terminal = image_terminal();
    let first = b64(&png_bytes(8, 8));
    let second = b64(&png_bytes(16, 16));
    let first_split = (first.len() / 2) & !3;
    let second_split = (second.len() / 2) & !3;

    terminal.note_apc_payload(&apc_b64(
        "i=7,f=100,m=1",
        std::str::from_utf8(&first[..first_split]).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64(
        "i=9,f=100,m=1",
        std::str::from_utf8(&second[..second_split]).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64(
        "i=7,m=1",
        std::str::from_utf8(&first[first_split..]).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64(
        "i=9,m=1",
        std::str::from_utf8(&second[second_split..]).unwrap(),
    ));
    terminal.note_apc_payload(&apc("i=7,m=0", b""));
    terminal.note_apc_payload(&apc("i=9,m=0", b""));

    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((8, 8)));
    assert_eq!(
        store.get(2).map(image::RgbaImage::dimensions),
        Some((16, 16))
    );
    drop(store);
    assert_eq!(
        terminal.kitty_ids.get(&7),
        Some(&1),
        "client i maps to its store id"
    );
    assert_eq!(terminal.kitty_ids.get(&9), Some(&2));
}

#[test]
fn kitty_continuation_without_a_session_drops() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc_b64("m=1", "QUJD"));
    terminal.note_apc_payload(&apc("m=0", b""));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_second_header_replaces_the_session() {
    let mut terminal = image_terminal();
    let second = b64(&png_bytes(8, 8));

    terminal.note_apc_payload(&apc_b64(
        "i=7,f=100,m=1",
        std::str::from_utf8(&b64(&png_bytes(16, 16))).unwrap(),
    ));
    terminal.note_apc_payload(&apc_b64(
        "i=7,f=100,m=1",
        std::str::from_utf8(&second).unwrap(),
    ));
    terminal.note_apc_payload(&apc("i=7,m=0", b""));

    let store = terminal.images.lock().unwrap();
    assert_eq!(
        store.get(1).map(image::RgbaImage::dimensions),
        Some((8, 8)),
        "the first session's bytes died with its replaced header"
    );
}

#[test]
fn kitty_transmission_refusals_answer_the_uniform_error() {
    // Every forbidden medium answers the one identical error — no
    // filesystem, no temp file, no shared memory, no probing surface.
    assert_eq!(
        super::kitty_error_reply(Some(9)),
        b"\x1b_Gi=9;EBADF:Failed to read image file\x1b\\".to_vec()
    );
    assert_eq!(
        super::kitty_error_reply(None),
        b"\x1b_GEBADF:Failed to read image file\x1b\\".to_vec()
    );

    for refused in ["t=f", "t=t", "t=s"] {
        let mut terminal = image_terminal();
        terminal.note_apc_payload(&apc(&format!("{refused},i=9,f=100"), &png_bytes(8, 8)));

        assert_eq!(cell_image(&terminal, 0, 0), None, "{refused}");
        assert!(
            terminal.images.lock().unwrap().get(1).is_none(),
            "{refused} never crosses the seam"
        );
    }
}

#[test]
fn kitty_o_z_payloads_inflate() {
    let mut terminal = image_terminal();
    let compressed = zlib_bytes(&raw_rgba(2, 2));
    terminal.note_apc_payload(&apc("a=T,f=32,s=2,v=2,c=1,r=1,o=z", &compressed));

    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((2, 2)));
}

#[test]
fn kitty_over_dimension_and_pixel_budget_drop_whole() {
    let mut terminal = image_terminal();
    // 8193 px wide is past the dimension ceiling; 5000x4000 is past
    // the 16 Mpx allocation budget at four bytes a pixel.
    terminal.note_apc_payload(&apc("f=32,s=8193,v=1,c=1,r=1", &raw_rgba(1, 1)));
    terminal.note_apc_payload(&apc("f=32,s=5000,v=4000,c=1,r=1", &raw_rgba(1, 1)));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    let store = terminal.images.lock().unwrap();
    assert!(store.get(1).is_none() && store.get(2).is_none());
}

#[test]
fn kitty_over_cap_accumulation_drops_the_session_whole() {
    let mut terminal = image_terminal();
    // 3000x3000 RGBA is 36 MB — under the pixel budget, over the
    // 32 MiB payload cap, so the accumulation check is what fires.
    let huge = raw_rgba(3000, 3000);
    terminal.note_apc_payload(&apc("f=32,s=3000,v=3000,m=1", &huge));
    terminal.note_apc_payload(&apc("m=0", b""));

    assert_eq!(cell_image(&terminal, 0, 0), None, "never half-buffered");
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_payload_without_leading_g_is_silence() {
    let mut terminal = image_terminal();
    // SOS/PM strings share the APC state; anything not carrying the
    // kitty introducer never reaches the machine.
    terminal.note_apc_payload(b"ga=q");
    terminal.note_apc_payload(b"");
    terminal.note_apc_payload(b"Xm=1;QUJD");

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_x_y_offsets_crop_the_displayed_region() {
    let mut terminal = image_terminal();
    // The 4x4 raw image with x=2,y=2 displays its bottom-right
    // quadrant: the stored pixels are the crop.
    terminal.note_apc_payload(&apc("a=T,f=32,s=4,v=4,c=1,r=1,x=2,y=2", &raw_rgba(4, 4)));

    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    let store = terminal.images.lock().unwrap();
    assert_eq!(store.get(1).map(image::RgbaImage::dimensions), Some((2, 2)));
}

#[test]
fn kitty_retransmit_remaps_the_client_id() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(16, 16)));

    assert_eq!(
        terminal.kitty_ids.get(&7),
        Some(&2),
        "the map follows the latest"
    );
    let store = terminal.images.lock().unwrap();
    assert!(store.get(1).is_some(), "the old pixels ride the budget");
    assert!(store.get(2).is_some());
}

#[test]
fn kitty_malformed_base64_drops_the_chunk_whole() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc_b64("f=100,m=1", "@@@"));
    terminal.note_apc_payload(&apc_b64("m=1", "QUJD"));
    terminal.note_apc_payload(&apc("m=0", b""));

    assert_eq!(
        cell_image(&terminal, 0, 0),
        None,
        "the session died with its bad chunk"
    );
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

#[test]
fn kitty_images_enabled_false_is_inert() {
    let mut terminal = image_terminal();
    terminal.images_enabled = false;
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));

    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

// ===== Kitty queries, placements, deletion (kitty-images spec) =====

#[test]
fn kitty_reply_builder_is_byte_exact() {
    assert_eq!(
        super::kitty_reply(Some(7), "OK"),
        b"\x1b_Gi=7;OK\x1b\\".to_vec()
    );
    assert_eq!(super::kitty_reply(None, "OK"), b"\x1b_GOK\x1b\\".to_vec());
    assert_eq!(
        super::kitty_error_reply(Some(9)),
        b"\x1b_Gi=9;EBADF:Failed to read image file\x1b\\".to_vec()
    );
}

#[test]
fn kitty_feature_lists_are_true_of_the_implementation() {
    // Exactly what each e= group's answer names — the keys this
    // implementation parses and honors, nothing more.
    assert_eq!(
        super::kitty_feature_list(b'T'),
        "t=d,f=24,f=32,f=100,o=z,s,v,m,i,I,q"
    );
    assert_eq!(super::kitty_feature_list(b't'), "a=T,a=t,c,r,x,y");
    assert_eq!(super::kitty_feature_list(b'p'), "a=p,p,i,I,z");
    assert_eq!(
        super::kitty_feature_list(b'd'),
        "d=a,d=A,d=i,d=I,d=n,d=N,d=c,d=C"
    );
}

#[test]
fn kitty_query_answers_ok_for_a_live_image() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));

    let keys = super::parse_kitty_keys(b"i=7").expect("the query's keys");
    let images = terminal.images.lock().unwrap();
    assert_eq!(
        super::kitty_query_reply(&keys, &terminal.kitty_ids, &images),
        Some(b"\x1b_Gi=7;OK\x1b\\".to_vec())
    );

    // A number names the image too — the store id itself (OQ-1).
    let by_number = super::parse_kitty_keys(b"I=1").expect("the number query");
    assert_eq!(
        super::kitty_query_reply(&by_number, &terminal.kitty_ids, &images),
        Some(b"\x1b_GOK\x1b\\".to_vec()),
        "I= names by number; no i= rides the reply"
    );
}

#[test]
fn kitty_query_answers_the_error_for_unknown_or_freed_images() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));
    // Free the pixels: the id maps but nothing stands behind it.
    terminal.images.lock().unwrap().remove(1);

    let unknown = super::parse_kitty_keys(b"i=7").expect("the query's keys");
    let images = terminal.images.lock().unwrap();
    assert_eq!(
        super::kitty_query_reply(&unknown, &terminal.kitty_ids, &images),
        Some(b"\x1b_Gi=7;EBADF:Failed to read image file\x1b\\".to_vec())
    );
}

#[test]
fn kitty_query_suppression_honors_q1_and_q2() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));

    // q=1 silences the OK answer; the error answer still goes.
    let quiet_ok = super::parse_kitty_keys(b"i=7,q=1").expect("keys");
    let images = terminal.images.lock().unwrap();
    assert_eq!(
        super::kitty_query_reply(&quiet_ok, &terminal.kitty_ids, &images),
        None
    );
    let quiet_error = super::parse_kitty_keys(b"i=9,q=1").expect("keys");
    assert_eq!(
        super::kitty_query_reply(&quiet_error, &terminal.kitty_ids, &images),
        Some(b"\x1b_Gi=9;EBADF:Failed to read image file\x1b\\".to_vec())
    );

    // q=2 silences everything.
    let quiet_all = super::parse_kitty_keys(b"i=9,q=2").expect("keys");
    assert_eq!(
        super::kitty_query_reply(&quiet_all, &terminal.kitty_ids, &images),
        None
    );
    drop(images);

    // A query naming no image at all is silence, never a reply.
    let bare = super::parse_kitty_keys(b"").expect("keys");
    let images = terminal.images.lock().unwrap();
    assert_eq!(
        super::kitty_query_reply(&bare, &terminal.kitty_ids, &images),
        None
    );
}

#[test]
fn kitty_e_queries_answer_the_feature_lists() {
    let keys = super::parse_kitty_keys(b"i=1,e=T").expect("keys");
    let ids = std::collections::HashMap::new();
    let images = super::ImageStore::default();
    assert_eq!(
        super::kitty_query_reply(&keys, &ids, &images),
        Some(b"\x1b_Gi=1;OK t=d,f=24,f=32,f=100,o=z,s,v,m,i,I,q\x1b\\".to_vec())
    );

    let display = super::parse_kitty_keys(b"e=t").expect("keys");
    assert_eq!(
        super::kitty_query_reply(&display, &ids, &images),
        Some(b"\x1b_GOK a=T,a=t,c,r,x,y\x1b\\".to_vec())
    );
}

#[test]
fn kitty_place_seats_a_transmitted_image_at_the_cursor() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100,c=2,r=2", &png_bytes(8, 8)));
    assert_eq!(
        cell_image(&terminal, 0, 0),
        None,
        "transmit-only placed nothing"
    );

    // Without a placement id the cells ride the image's own id.
    terminal.note_apc_payload(&apc("a=p,i=7,c=2,r=2", b""));
    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(1),
                "cell ({line},{col})"
            );
        }
    }
}

#[test]
fn kitty_re_place_moves_the_placements_cells_and_reuses_data() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));

    // The placement seats under its own id (a fresh store entry), so
    // the move sweep takes exactly it.
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=2,r=2", b""));
    for line in 0..2 {
        for col in 0..2 {
            assert_eq!(
                cell_image(&terminal, line, col),
                Some(2),
                "cell ({line},{col})"
            );
        }
    }

    // The re-place at the cursor (now below the first placement)
    // clears the old cells and seats the same id again — the data
    // reused, no fresh store entry.
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1", b""));
    assert_eq!(
        cell_image(&terminal, 0, 0),
        None,
        "the old cells moved away"
    );
    assert_eq!(
        cell_image(&terminal, 2, 0),
        Some(2),
        "the same id re-seated"
    );
    let store = terminal.images.lock().unwrap();
    assert!(store.get(2).is_some(), "the placement's pixels stand");
    assert!(
        store.get(3).is_none(),
        "no fresh entry — the data is reused"
    );
    assert_eq!(terminal.kitty_placements.get(&3).map(|p| p.cells), Some(2));
}

#[test]
fn kitty_delete_by_name_clears_placements_and_uppercase_frees() {
    // Lowercase: the cells go, the pixels stand.
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=d,d=i7", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(
        terminal.images.lock().unwrap().get(1).is_some(),
        "lowercase keeps the data"
    );

    // Uppercase: the pixels free too, and the id map forgets.
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=d,d=I7", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert!(
        terminal.images.lock().unwrap().get(1).is_none(),
        "uppercase frees"
    );
    assert!(!terminal.kitty_ids.contains_key(&7));
}

#[test]
fn kitty_delete_by_name_sweeps_the_placements_too() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1", b""));
    assert_eq!(cell_image(&terminal, 0, 0), Some(2));

    // Deleting the image takes its placements' cells and pixels.
    terminal.note_apc_payload(&apc("a=d,d=I7", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
    let store = terminal.images.lock().unwrap();
    assert!(store.get(1).is_none() && store.get(2).is_none());
    assert!(terminal.kitty_placements.is_empty());
}

#[test]
fn kitty_delete_by_name_resolves_as_a_number_when_no_client_id_matches() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    // No client id 1 was ever declared; the name resolves as the
    // number (the store id itself).
    terminal.note_apc_payload(&apc("a=d,d=i1", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
}

#[test]
fn kitty_delete_newest_takes_the_last_transmitted_image() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    // The cursor moved below the first placement; both images stand.
    assert_eq!(cell_image(&terminal, 0, 0), Some(1));
    assert_eq!(cell_image(&terminal, 1, 0), Some(2));

    terminal.note_apc_payload(&apc("a=d,d=N", b""));
    assert_eq!(
        cell_image(&terminal, 1, 0),
        None,
        "the newest image's cells go"
    );
    let store = terminal.images.lock().unwrap();
    assert!(store.get(2).is_none(), "N frees the newest");
    assert!(store.get(1).is_some(), "the older image stands");
}

#[test]
fn kitty_delete_all_sweeps_everything() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));

    terminal.note_apc_payload(&apc("a=d,d=a", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
    assert_eq!(cell_image(&terminal, 1, 0), None);
    {
        let store = terminal.images.lock().unwrap();
        assert!(
            store.get(1).is_some() && store.get(2).is_some(),
            "a keeps the data"
        );
    }

    // Re-place from the standing pixels, then A takes everything.
    terminal.note_apc_payload(&apc("a=p,i=1,c=1,r=1", b""));
    terminal.note_apc_payload(&apc("a=d,d=A", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None);
    {
        let store = terminal.images.lock().unwrap();
        assert!(
            store.get(1).is_none() && store.get(2).is_none(),
            "A frees all"
        );
    }
    assert!(terminal.kitty_ids.is_empty());
}

#[test]
fn kitty_delete_visible_sweeps_the_shown_rows_and_c_frees_them() {
    let mut terminal = image_terminal();
    // The fixture's grid is 80x24: a one-row full-width image, then a
    // thirty-row placement whose scroll push rides the first image's
    // row six lines into scrollback — its cells survive only there,
    // at columns past the tall placement's three-column width.
    terminal.note_apc_payload(&apc("i=1,a=T,f=100,c=80,r=1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("i=2,a=T,f=100,c=3,r=30", &png_bytes(8, 8)));
    assert!(
        cell_image(&terminal, -7, 3).is_some(),
        "the first image rides in scrollback"
    );
    assert!(
        cell_image(&terminal, 0, 0).is_some(),
        "the tall placement covers the screen"
    );

    // c: the visible screen's placements go; the scrollback stands.
    terminal.note_apc_payload(&apc("a=d,d=c", b""));
    assert_eq!(cell_image(&terminal, 0, 0), None, "the visible cells swept");
    assert!(cell_image(&terminal, -7, 3).is_some(), "scrollback stands");
    {
        let store = terminal.images.lock().unwrap();
        assert!(
            store.get(1).is_some() && store.get(2).is_some(),
            "c keeps the data"
        );
    }

    // C on the re-placed tall image frees what was visible; the
    // scrollback image's pixels and cells stand.
    terminal.note_apc_payload(&apc("a=p,i=2,c=1,r=1", b""));
    terminal.note_apc_payload(&apc("a=d,d=C", b""));
    assert_eq!(
        cell_image(&terminal, 23, 0),
        None,
        "the re-placed cells swept"
    );
    {
        let store = terminal.images.lock().unwrap();
        assert!(
            store.get(2).is_none(),
            "the freed visible image's pixels go"
        );
        assert!(
            store.get(1).is_some(),
            "the scrollback image's pixels stand"
        );
    }
}

#[test]
fn kitty_region_and_unknown_deletes_are_ignored() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=T,f=100,c=1,r=1", &png_bytes(8, 8)));

    for ignored in ["d=x0,0,1,1", "d=y", "d=z5", "d=q"] {
        terminal.note_apc_payload(&apc(&format!("a=d,{ignored}"), b""));
    }

    assert_eq!(cell_image(&terminal, 0, 0), Some(1), "nothing was deleted");
    assert!(terminal.images.lock().unwrap().get(1).is_some());
}

#[test]
fn kitty_command_sequences_never_open_a_session() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("a=q,i=1,m=1", b""));
    terminal.note_apc_payload(&apc("m=0", b""));
    assert!(terminal.kitty_chunks.is_empty());
    assert!(terminal.images.lock().unwrap().get(1).is_none());
}

// ===== Kitty z-layers (kitty-images spec) =====

#[test]
fn store_layers_default_beneath_and_record_on_ask() {
    let mut store = super::ImageStore::default();
    store.insert(
        1,
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255])),
    );
    assert_eq!(store.layer_of(1), -1, "an unrecorded id draws beneath");

    store.set_layer(1, 2);
    assert_eq!(store.layer_of(1), 2, "above the glyphs at z>=0");
    store.set_layer(1, -3);
    assert_eq!(store.layer_of(1), -3, "beneath at z<0");

    // A freed or evicted id's layer dies with its pixels.
    store.remove(1);
    assert_eq!(store.layer_of(1), -1);

    store.insert(
        2,
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255])),
    );
    store.set_layer(2, 1);
    store.clear();
    assert_eq!(store.layer_of(2), -1, "the free-all takes the layers too");
}

#[test]
fn kitty_transmissions_record_the_asked_layer() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=1,a=T,f=100,c=1,r=1,z=3", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("i=2,a=T,f=100,c=1,r=1,z=-1", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("i=3,a=T,f=100,c=1,r=1", &png_bytes(8, 8)));

    let store = terminal.images.lock().unwrap();
    assert_eq!(store.layer_of(1), 3, "an explicit z>=0 asks above");
    assert_eq!(store.layer_of(2), -1, "an explicit z<0 asks beneath");
    assert_eq!(store.layer_of(3), -1, "an absent z reads as beneath");
}

#[test]
fn kitty_placements_carry_and_inherit_their_layer() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100,z=4", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1", b""));
    terminal.note_apc_payload(&apc("a=p,i=7,p=4,c=1,r=1,z=-2", b""));

    let store = terminal.images.lock().unwrap();
    let cells_three = terminal.kitty_placements.get(&3).map(|p| p.cells);
    let cells_four = terminal.kitty_placements.get(&4).map(|p| p.cells);
    assert_eq!(
        store.layer_of(cells_three.expect("placement 3 seated")),
        4,
        "an absent z inherits its image's layer"
    );
    assert_eq!(
        store.layer_of(cells_four.expect("placement 4 seated")),
        -2,
        "the placement's own z overrides"
    );
}

#[test]
fn iterm_images_stay_beneath_by_default() {
    let mut terminal = image_terminal();
    let wire = b64(&png_bytes(8, 8));
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(&wire);
    terminal.note_inline_image(&[b"File=inline=1".to_vec(), b"width=4".to_vec(), name]);

    assert_eq!(
        terminal.images.lock().unwrap().layer_of(1),
        -1,
        "iterm images never enter the layer map"
    );
}

#[test]
fn evicted_layers_die_with_their_pixels() {
    let mut store = super::ImageStore::default();
    let pixel = || image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
    // A zero budget evicts on the second insert — the oldest dies
    // while the newest stands.
    store.insert_with_budget(1, pixel(), 0);
    store.set_layer(1, 2);
    store.insert_with_budget(2, pixel(), 0);

    assert!(store.get(1).is_none(), "the pixels went with the budget");
    assert_eq!(
        store.layer_of(1),
        -1,
        "eviction takes the layer with the pixels, like a free"
    );
    assert!(store.get(2).is_some(), "the newest stands under the cap");
}

#[test]
fn kitty_replaces_move_their_layer_on_an_explicit_z() {
    let mut terminal = image_terminal();
    terminal.note_apc_payload(&apc("i=7,f=100,z=4", &png_bytes(8, 8)));
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1", b""));
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1,z=-2", b""));
    terminal.note_apc_payload(&apc("a=p,i=7,p=3,c=1,r=1", b""));
    terminal.note_apc_payload(&apc("a=p,i=7,c=1,r=1,z=1", b""));

    let store = terminal.images.lock().unwrap();
    let cells = terminal
        .kitty_placements
        .get(&3)
        .map(|p| p.cells)
        .expect("placement 3 seated");
    assert_eq!(
        store.layer_of(cells),
        -2,
        "an explicit z moves the seat; the later absent one keeps it"
    );
    let image_id = terminal
        .kitty_ids
        .get(&7)
        .copied()
        .expect("image 7 transmitted");
    assert_eq!(
        store.layer_of(image_id),
        1,
        "a z on the image's own re-place moves the transmission too"
    );
}

fn apc(keys: &str, payload: &[u8]) -> Vec<u8> {
    let mut bytes = format!("G{keys}").into_bytes();
    if !payload.is_empty() {
        bytes.push(b';');
        bytes.extend_from_slice(&b64(payload));
    }
    bytes
}

/// The wire form whose base64 slice is already encoded (for chunks
/// split at a base64 boundary, exactly like real clients).
fn apc_b64(keys: &str, encoded: &str) -> Vec<u8> {
    format!("G{keys};{encoded}").into_bytes()
}

/// Flat RGBA bytes for the `f=32` raw path.
fn raw_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..width * height {
        bytes.extend_from_slice(&[10, 20, 30, 255]);
    }
    bytes
}

/// zlib-compress bytes the `o=z` wire form arrives in.

// --- the image paste's terminal half (paste-image spec, PI-1) ---

#[test]
fn an_image_pastes_its_path_visible_at_the_bash_prompt() {
    // The paste-image road's own half: `paste` writes the cache
    // file's path to the PTY through the same channel a text paste
    // rides, and the shell's echo lands it on the grid as ordinary
    // text — the path is the paste's one visible trace, so a road
    // regression here blanks the prompt line under the user's hand.
    // A real interactive bash on the engine's own PTY drives the
    // echo (the toggle-churn pin's harness); the owner walk covers
    // the render on real hardware (docs/docs/testing.md).
    use alacritty_terminal::tty::Shell as PtyShell;
    use std::collections::HashMap;

    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut env = HashMap::new();
    env.insert("PS1".to_string(), "P$ ".to_string());
    let terminal = Terminal::new(
        Box::new(PlainHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new(
                "/bin/bash".to_owned(),
                vec!["--norc".to_owned(), "-i".to_owned()],
            )),
            drain_on_exit: true,
            env,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn an interactive bash");

    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    while !visible_text(&terminal).contains("P$") {
        assert!(
            Instant::now() < deadline,
            "no first prompt: {:?}",
            visible_text(&terminal)
        );
        while rx.try_recv().is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    while rx.try_recv().is_ok() {}

    let path = "/home/u/.cache/dropterm/pastes/paste-20261119-101010-1.png";
    terminal.paste(path);

    // Give bash a moment to echo, then drain and dump the grid.
    std::thread::sleep(std::time::Duration::from_millis(500));
    while rx.try_recv().is_ok() {}
    let text = visible_text(&terminal);
    println!(
        "=== grid after paste ===\n{text}\n=== contains path: {} ===",
        text.contains("paste-20261119")
    );
    assert!(
        text.contains(path),
        "the pasted path is not on the grid; grid:\n{text}"
    );
}

/// The family-recording test host: [`PlainHost`]'s measurement with
/// a `set_family` that answers `true` on a real change — the seam
/// the GPUI host implements for real, minus the toolkit. The
/// substitution is recorded on the struct; the engine owns its host
/// in a box, so the recorded state's only observable is the
/// change/no-change answer itself.
#[derive(Default)]
struct FamilyHost {
    inner: PlainHost,
    family: Option<String>,
}

impl TextHost for FamilyHost {
    fn buffer(&self) -> &Buffer {
        self.inner.buffer()
    }

    fn buffer_mut(&mut self) -> &mut Buffer {
        self.inner.buffer_mut()
    }

    fn buffer_weak(&self) -> std::sync::Weak<Buffer> {
        self.inner.buffer_weak()
    }

    fn redraw(&self) -> bool {
        self.inner.redraw()
    }

    fn init_and_measure(&mut self, attrs: &Attrs, metrics: &Metrics) -> (f32, f32) {
        self.inner.init_and_measure(attrs, metrics)
    }

    fn remeasure(&mut self, attrs: &Attrs) -> (f32, f32) {
        self.inner.remeasure(attrs)
    }

    fn metrics_differ(&self, metrics: &Metrics) -> bool {
        self.inner.metrics_differ(metrics)
    }

    fn shape(&mut self) {
        self.inner.shape();
    }

    fn set_family(&mut self, family: &str) -> bool {
        let changed = self.family.as_deref() != Some(family);
        if changed {
            self.family = Some(family.to_string());
        }
        changed
    }
}

#[test]
fn a_family_change_answers_true_once_and_remeasures() {
    // The live-font pin: a real substitution re-measures the cell
    // (the host's `set_family` answers `true`, the engine runs
    // `update_cell_size` and reports the change), and an already-
    // carried family answers `false` — a tick's fleet pass over a
    // pane that booted in the picked face re-measures nothing.
    use alacritty_terminal::tty::Shell as PtyShell;

    let (tx, _rx) = mpsc::unbounded_channel();
    let mut terminal = Terminal::new(
        Box::new(FamilyHost::default()),
        TabId(0),
        tx,
        Config::default(),
        &Options {
            shell: Some(PtyShell::new("/bin/sh".to_owned(), Vec::new())),
            drain_on_exit: true,
            ..Options::default()
        },
        &isolated_options(),
        &Colors::default(),
    )
    .expect("spawn a /bin/sh family test terminal");

    let before = terminal.size().cell_width;
    assert!(
        terminal.set_font_family("DejaVu Sans Mono"),
        "a first substitution is a real change"
    );
    assert_eq!(
        terminal.size().cell_width,
        before,
        "the re-measure runs and lands a valid cell (same space glyph, same width)"
    );
    assert!(
        !terminal.set_font_family("DejaVu Sans Mono"),
        "the carried family is a no-op"
    );
    assert!(
        !terminal.set_font_family("DejaVu Sans Mono"),
        "still a no-op — the host's recorded state owns the answer"
    );
}

#[test]
fn a_fixed_family_host_answers_false_and_stays_healthy() {
    // The default seam: a host whose family is fixed at construction
    // (the trait's default answer) never reports a change, and the
    // engine takes that as "nothing to re-measure".
    let mut terminal = spawn_grid_terminal();
    assert!(
        !terminal.set_font_family("Fira Mono"),
        "PlainHost's family is fixed — no change, no re-measure"
    );
    assert_eq!(
        terminal.zoom_adj(),
        0,
        "the engine's own state is untouched"
    );
}
