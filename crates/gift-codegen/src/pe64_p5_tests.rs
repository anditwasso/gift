// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pe64` (part 5).

use super::p3_tests::{build_showcase_01_payment_ledger, build_showcase_02_fib_compute};
use super::p4_tests::{build_showcase_03_outcome4_async, build_showcase_04_ct_mac};
use super::*;

#[cfg(feature = "cranelift-backend")]
#[test]
fn pe64_showcases_parse_with_object_pe_file64() {
    use object::read::pe::{ImageThunkData, PeFile64};
    use object::{Architecture, Object, ObjectSection};

    let cases: [(&str, UpqModule, bool); 4] = [
        (
            "showcase_01_payment_ledger",
            build_showcase_01_payment_ledger(),
            true,
        ),
        (
            "showcase_02_fib_compute",
            build_showcase_02_fib_compute(),
            false,
        ),
        (
            "showcase_03_outcome4_async",
            build_showcase_03_outcome4_async(),
            true,
        ),
        ("showcase_04_ct_mac", build_showcase_04_ct_mac(), true),
    ];

    for (label, module, expect_bss) in cases {
        let pe_bytes = compile_upq_to_windows_pe64(&module)
            .unwrap_or_else(|e| panic!("{label}: compile failed: {e}"));
        let info = validate_pe64(&pe_bytes)
            .unwrap_or_else(|e| panic!("{label}: validate_pe64 failed: {e}"));
        let parsed = PeFile64::parse(pe_bytes.as_slice())
            .unwrap_or_else(|e| panic!("{label}: object::PeFile64::parse failed: {e}"));

        assert_eq!(
            parsed.architecture(),
            Architecture::X86_64,
            "{label}: architecture"
        );
        assert_eq!(
            parsed.entry(),
            PE64_IMAGE_BASE + u64::from(info.address_of_entry_point),
            "{label}: entry VA"
        );

        let sec_names: Vec<String> = parsed
            .sections()
            .map(|s| s.name().expect("section name").to_owned())
            .collect();
        let expected_secs: Vec<&str> = if expect_bss {
            vec![".text", ".idata", ".bss"]
        } else {
            vec![".text", ".idata"]
        };
        assert_eq!(sec_names, expected_secs, "{label}: section table");

        let import_table = parsed
            .import_table()
            .expect("import_table parse")
            .expect("import_table present");
        let mut descs = import_table.descriptors().expect("import descriptors");
        let desc = descs
            .next()
            .expect("descriptor read")
            .expect("kernel32 descriptor present");
        let dll = import_table
            .name(desc.name.get(object::LittleEndian))
            .expect("dll name");
        assert_eq!(dll, b"kernel32.dll", "{label}: imported DLL");

        let mut thunks = import_table
            .thunks(desc.original_first_thunk.get(object::LittleEndian))
            .expect("ILT thunks");
        let mut syms = Vec::new();
        while let Some(thunk) = thunks
            .next::<object::pe::ImageNtHeaders64>()
            .expect("thunk")
        {
            let (_hint, name) = import_table
                .hint_name(thunk.address())
                .expect("hint/name entry");
            syms.push(String::from_utf8_lossy(name).into_owned());
        }
        assert_eq!(
            syms,
            vec!["ExitProcess", "GetStdHandle", "WriteFile"],
            "{label}: symbols"
        );
        assert!(
            descs.next().expect("end of descriptors").is_none(),
            "{label}: single DLL"
        );
    }
}
