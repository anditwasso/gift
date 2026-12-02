// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mem::place_trie`.

use super::*;

fn drop_ob(place: Place, kind: DropKind) -> DropObligation {
    DropObligation { place, kind }
}

#[test]
fn partial_move_field_a_allows_reading_field_b() {
    let mut trie = PlaceTrie::new();
    trie.declare_local_with_fields(0, 2);
    let (s, sa, sb) = (
        Place::local(0),
        Place::local(0).field(0),
        Place::local(0).field(1),
    );

    assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::Clean));
    assert!(trie.mark_init(&s).is_ok());
    assert_eq!(trie.state_of(&s), Some(InitState::Init));

    assert!(trie.mark_moved(&sa).is_ok());
    assert_eq!(
        (trie.state_of(&s), trie.state_of(&sa), trie.state_of(&sb)),
        (
            Some(InitState::PartiallyMoved),
            Some(InitState::Moved),
            Some(InitState::Init)
        )
    );
    assert_eq!(trie.check_readable(&sb), Ok(()));
    assert_eq!(
        trie.check_readable(&sa),
        Err(PlaceError::UseAfterMove(sa.clone()))
    );
    assert_eq!(
        trie.check_readable(&s),
        Err(PlaceError::UseOfPartiallyMoved(s))
    );

    let sa_nested = sa.field(0);
    assert_eq!(trie.state_of(&sa_nested), Some(InitState::Moved));
    assert_eq!(
        trie.check_readable(&sa_nested),
        Err(PlaceError::UseAfterMove(sa_nested))
    );
}

#[test]
fn rebuilding_partially_moved_struct_restores_full_init() {
    let mut trie = PlaceTrie::new();
    trie.declare_local_with_fields(0, 2);
    let (s, sa, sb) = (
        Place::local(0),
        Place::local(0).field(0),
        Place::local(0).field(1),
    );

    assert!(trie.mark_init(&s).is_ok());
    assert!(trie.mark_moved(&sa).is_ok());
    assert_eq!(trie.check_reinit(&sa), Ok(ReinitStatus::Clean));
    assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwritePartial));

    assert!(trie.mark_init(&sa).is_ok());
    assert_eq!(
        (trie.state_of(&sa), trie.state_of(&sb), trie.state_of(&s)),
        (
            Some(InitState::Init),
            Some(InitState::Init),
            Some(InitState::Init)
        )
    );
    assert_eq!(trie.check_readable(&s), Ok(()));
    assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwriteLive));
}

#[test]
fn conditional_branch_init_and_move_join_conservatively() {
    let mut base = PlaceTrie::new();
    base.declare_local(0);
    base.declare_local(1);
    base.declare_local_with_fields(2, 2);
    let (x, y, s) = (Place::local(0), Place::local(1), Place::local(2));

    assert!(base.mark_init(&y).is_ok());
    assert!(base.mark_init(&s).is_ok());

    let mut branch_a = base.clone();
    assert!(branch_a.mark_init(&x).is_ok());
    assert!(branch_a.mark_moved(&s.field(0)).is_ok());
    let mut branch_b = base;
    assert!(branch_b.mark_moved(&y).is_ok());

    let joined = PlaceTrie::join_branches(&branch_a, &branch_b);
    assert_eq!(joined.state_of(&x), Some(InitState::PartiallyMoved));
    assert!(joined.check_readable(&x).is_err());
    assert_eq!(
        joined.check_reinit(&x),
        Ok(ReinitStatus::ConditionalDropRequired)
    );
    assert_eq!(joined.state_of(&y), Some(InitState::PartiallyMoved));
    assert!(joined.check_readable(&y).is_err());
    assert_eq!(
        joined.state_of(&s.field(0)),
        Some(InitState::PartiallyMoved)
    );
    assert_eq!(joined.check_readable(&s.field(1)), Ok(()));
    assert_eq!(
        joined.compute_lifo_drops(),
        vec![
            drop_ob(s.field(1), DropKind::Static),
            drop_ob(s.field(0), DropKind::Conditional),
            drop_ob(y, DropKind::Conditional),
            drop_ob(x, DropKind::Conditional),
        ]
    );
}

#[test]
fn lifo_drop_ordering_skips_moved_subfields_and_uninit_locals() {
    let mut trie = PlaceTrie::new();
    trie.declare_local(10);
    trie.declare_local(20);
    trie.declare_local_with_fields(30, 3);
    trie.declare_local(40);
    assert!(trie.mark_init(&Place::local(10)).is_ok());
    assert!(trie.mark_init(&Place::local(30)).is_ok());
    assert!(trie.mark_moved(&Place::local(30).field(1)).is_ok());
    assert!(trie.mark_init(&Place::local(40)).is_ok());
    assert!(trie.mark_moved(&Place::local(40)).is_ok());
    assert_eq!(
        trie.compute_lifo_drops(),
        vec![
            drop_ob(Place::local(30).field(2), DropKind::Static),
            drop_ob(Place::local(30).field(0), DropKind::Static),
            drop_ob(Place::local(10), DropKind::Static),
        ]
    );
}
