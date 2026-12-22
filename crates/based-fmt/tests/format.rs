//! Formatter conformance: the canonical worked examples are stable under `based fmt`
//! (a no-op), formatting is idempotent + reparses, and each construct renders in its
//! canonical shape.

use based_ast::FileId;
use based_fmt::format_source;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// The committed worked examples define the canonical style: formatting them must
/// change nothing, or the formatter and the style have diverged.
#[test]
fn canonical_examples_are_a_noop() {
    let files = [
        "spec/examples/commerce/order/model.bsl",
        "spec/examples/commerce/order/queries.bsl",
        "spec/examples/commerce/user/model.bsl",
        "spec/examples/commerce/org/model.bsl",
        "spec/examples/commerce/product/model.bsl",
        "spec/examples/commerce/product/queries.bsl",
        "spec/examples/commerce/order_item/model.bsl",
        "spec/examples/commerce/membership/model.bsl",
        "examples/sqlite-quickstart/schema/order.bsl",
        "examples/sqlite-quickstart/schema/org.bsl",
        "examples/sqlite-quickstart/schema/queries.bsl",
        "examples/sqlite-quickstart/schema/user.bsl",
        "examples/mariadb-quickstart/schema/order.bsl",
        "examples/mariadb-quickstart/schema/org.bsl",
        "examples/mariadb-quickstart/schema/queries.bsl",
        "examples/mariadb-quickstart/schema/user.bsl",
        "examples/postgres-quickstart/schema/order.bsl",
        "examples/postgres-quickstart/schema/org.bsl",
        "examples/postgres-quickstart/schema/queries.bsl",
        "examples/postgres-quickstart/schema/user.bsl",
    ];
    for f in files {
        let src = read(f);
        let out = format_source(&src).unwrap();
        assert_eq!(out, src, "formatting churned {f}");
    }
}

/// Formatting is idempotent and its output always reparses (structure-preserving).
#[test]
fn idempotent_and_reparses() {
    let mut inputs: Vec<String> = Vec::new();
    for dir in ["tests/conformance-sema", "tests/conformance"] {
        for entry in fs::read_dir(repo_root().join(dir)).unwrap() {
            let path = entry.unwrap().path().join("input.bsl");
            if path.exists() {
                inputs.push(fs::read_to_string(path).unwrap());
            }
        }
    }
    for src in inputs {
        // Skip the deliberately-unparseable fixtures — an unparseable file is not formattable.
        let Ok(out) = format_source(&src) else {
            continue;
        };
        assert!(
            based_parser::parse_file(&out, FileId(0)).is_ok(),
            "formatted output did not reparse:\n{out}"
        );
        let twice = format_source(&out).unwrap();
        assert_eq!(out, twice, "formatting was not idempotent");
    }
}

fn fmt(src: &str) -> String {
    format_source(src).unwrap()
}

#[test]
fn time_and_bytes_primitives_round_trip() {
    let got = fmt("Event {\n start_at: time (default \"09:00:00\")\n payload: bytes?\n}");
    assert_eq!(
        got,
        "Event {\n  start_at: time (default \"09:00:00\")\n  payload:  bytes?\n}\n"
    );
}

#[test]
fn signed_numeric_defaults_round_trip() {
    let src = "Ledger {\n  a: int (default -5)\n  b: decimal(6, 2) (default -1.50)\n}\n";
    assert_eq!(
        fmt("Ledger {\n a: int (default - 5)\n b: decimal(6, 2) (default -1.50)\n}"),
        src
    );
    assert_eq!(fmt(src), src);
}

#[test]
fn field_type_column_aligns() {
    let got = fmt("Order {\n deleted_at: timestamp?\n fulfilled_by: User?\n total: int\n}");
    assert_eq!(
        got,
        "Order {\n  deleted_at:   timestamp?\n  fulfilled_by: User?\n  total:        int\n}\n"
    );
}

#[test]
fn inverse_ref_column_aligns() {
    let got = fmt("User {\n invited_users: User[] (User.invited_by)\n placed_orders: Order[] (Order.placed_by)\n}");
    assert_eq!(
        got,
        "User {\n  invited_users: User[]  (User.invited_by)\n  placed_orders: Order[] (Order.placed_by)\n}\n"
    );
}

#[test]
fn index_forms() {
    let got = fmt("W {\n a: int\n @index a\n @index(a, b)\n @index(a) unique\n}");
    assert_eq!(
        got,
        "W {\n  a: int\n  @index a\n  @index(a, b)\n  @index a unique\n}\n"
    );
}

#[test]
fn shape_inline_below_threshold_else_multiline() {
    // Short shapes stay on one line.
    assert_eq!(
        fmt("shape OrgRow from Org { id, name, slug }"),
        "shape OrgRow from Org { id, name, slug }\n"
    );
    // A wider shape breaks a field per line, aligning rename `=`.
    assert_eq!(
        fmt("shape OrderCard from Order { status, total, buyer = placed_by.name, org = org.name }"),
        "shape OrderCard from Order {\n  status\n  total\n  buyer = placed_by.name\n  org   = org.name\n}\n"
    );
}

#[test]
fn shape_nest_ref_formats_canonically() {
    // A named-shape nest prints `field -> Shape`, inline or one per line by width.
    assert_eq!(
        fmt("shape D from Order { total, buyer   ->   UserRef }"),
        "shape D from Order { total, buyer -> UserRef }\n"
    );
    assert_eq!(
        fmt("shape OrderDetail from Order { status, total, placed_by -> UserRef }"),
        "shape OrderDetail from Order {\n  status\n  total\n  placed_by -> UserRef\n}\n"
    );
}

#[test]
fn shape_flatten_formats_canonically() {
    // A far-side flattening projection prints `out = path { body }`, inline or one per
    // line by width, aligning the `=` with sibling reaches.
    assert_eq!(
        fmt("shape S from Stu { c  =  enr.crs  {  t  } }"),
        "shape S from Stu { c = enr.crs { t } }\n"
    );
    assert_eq!(
        fmt("shape StudentCourses from Student { name, courses = enrollments.course { title } }"),
        "shape StudentCourses from Student {\n  name\n  courses = enrollments.course { title }\n}\n"
    );
}

#[test]
fn like_lists_round_trip() {
    let src = "filter f(a, b) = body ~ all $a and not body ~ any $b;\n";
    assert_eq!(
        fmt("filter f(a, b) = body ~  all $a and not (body ~ any  $b);"),
        src
    );
    assert_eq!(fmt(src), src);
}

#[test]
fn query_block_inline_and_expanded_by_clause_count() {
    // 0 clauses: inline block.
    assert_eq!(
        fmt("query my() -> Card[] scoped Tenant { list Order; }"),
        "query my() -> Card[] scoped Tenant { list Order; }\n"
    );
    // 1 clause: still inline.
    assert_eq!(
        fmt("query my() -> Card[] { list Order where (org = $ctx.org); }"),
        "query my() -> Card[] { list Order where (org = $ctx.org); }\n"
    );
    // 2 clauses: expanded block, statement on one line.
    assert_eq!(
        fmt("query my() -> Card[] { list Order order (placed_at desc) page (2); }"),
        "query my() -> Card[] {\n  list Order order (placed_at desc) page (2);\n}\n"
    );
    // 3 clauses: a clause per line.
    assert_eq!(
        fmt("query p(org: Id) -> Card[] { list Product where (org = $org and active) order (created_at desc) page (20); }"),
        "query p(org: Id) -> Card[] {\n  list Product\n    where (org = $org and active)\n    order (created_at desc)\n    page (20);\n}\n"
    );
}

#[test]
fn stream_return_form_round_trips() {
    assert_eq!(
        fmt("query export() ->   stream   OrderCard scoped Tenant;"),
        "query export() -> stream OrderCard scoped Tenant;\n"
    );
    assert_eq!(
        fmt("query export() -> stream OrderCard { list Order; }"),
        "query export() -> stream OrderCard { list Order; }\n"
    );
}

#[test]
fn mutation_body_and_tx() {
    let got = fmt(
        "mutation m(e: text, c: text) -> R { tx { create User { email = $e } as u create Addr { user = $u.id, city = $c } } }",
    );
    assert_eq!(
        got,
        "mutation m(e: text, c: text) -> R {\n  tx {\n    create User { email = $e } as u;\n    create Addr { user = $u.id, city = $c };\n  }\n}\n"
    );
}

#[test]
fn predicate_precedence_parenthesizes_minimally() {
    // `or` under `and` needs parens; the redundant set around an `and` under `or` is dropped.
    let got = fmt("filter f = (a or b) and c;");
    assert_eq!(got, "filter f = (a or b) and c;\n");
    let got = fmt("filter g = a or (b and c);");
    assert_eq!(got, "filter g = a or b and c;\n");
}

#[test]
fn in_value_list_formats_canonically() {
    // Elements one-space separated; `not` needs no parens around the atom; the
    // single-bind form stays bare.
    let got = fmt("filter f = status in (open,waiting,  $extra) and id in $ids;");
    assert_eq!(
        got,
        "filter f = status in (open, waiting, $extra) and id in $ids;\n"
    );
    let got = fmt("filter g = not (status in (resolved, closed));");
    assert_eq!(got, "filter g = not status in (resolved, closed);\n");
}

#[test]
fn relation_any_by_formats_canonically() {
    let got = fmt("filter f = decks.any( by partner ,  live );");
    assert_eq!(got, "filter f = decks.any(by partner, live);\n");
}

#[test]
fn relation_any_formats_canonically() {
    let got = fmt("filter f = printings.any( digital = false and (lang = \"en\" or lang = \"ja\") ) and not decks.any( );");
    assert_eq!(
        got,
        "filter f = printings.any(digital = false and (lang = \"en\" or lang = \"ja\")) and not decks.any();\n"
    );
}

#[test]
fn comments_preserved_including_between_decorators() {
    let src = "# header\n@soft_delete(deleted_at)\n# between decorators\n@scope Tenant\nOrder {\n  deleted_at: timestamp?\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn comments_preserved_inside_model_body_including_trailing() {
    // A comment before the first field, between fields, and after the last field (before the
    // closing brace) all survive, re-indented to the body.
    // Field types align (`id:` pads to `name:`'s width); the comments interleave unchanged.
    let src = "M {\n  # leading\n  id:   Id\n  # between\n  name: text\n  # trailing\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn comments_preserved_inside_mutation_body_including_trailing() {
    let src = "mutation m(name: text) -> ok {\n  # leading\n  create M { name = $name };\n  # trailing\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn comments_preserved_inside_shape_body() {
    let src = "shape S from M {\n  # leading\n  aaaaaaaaaaaaaaaaaaaaaaa\n  bbbbbbbbbbbbbbbbbbbbbbb\n  # trailing\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn end_of_line_comments_on_fields_survive_aligned() {
    let src = "PatreonCredential {\n  id:         serial\n  account:    text (unique)   # \"creator\"\n  expires_at: text            # RFC 3339\n}\n";
    assert_eq!(
        fmt(src),
        "PatreonCredential {\n  id:         serial\n  account:    text (unique) # \"creator\"\n  expires_at: text          # RFC 3339\n}\n"
    );
}

#[test]
fn end_of_line_comments_on_headers_and_braces_survive() {
    let src = "@soft_delete(deleted_at) # soft\nOrder { # open\n  deleted_at: timestamp? # when\n} # close\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn end_of_line_comments_in_mutation_and_shape_bodies_survive() {
    let src = "mutation m(name: text) -> ok { # open\n  create M { name = $name }; # make it\n  create M { name = \"x\" };   # drop it\n} # close\n";
    assert_eq!(fmt(src), src);
    let src = "shape S from M {\n  aaaaaaaaaaaaaaaaaaaaaaa # first\n  bbbbbbbbbbbbbbbbbbbbbbb\n  c                       # third\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn end_of_line_comment_on_single_line_decl_survives() {
    let src = "enum Status { active, archived } # lifecycle\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn hash_inside_string_or_raw_is_not_a_comment() {
    let src = "M {\n  tag: text (default \"#x\") # real\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn comments_collapsed_into_one_line_construct_keep_their_text() {
    let src = "mutation m(name: text) -> ok {\n  create M { # a\n    name = $name # b\n  };\n}\n";
    let out = fmt(src);
    assert!(out.contains("# a") && out.contains("# b"), "{out}");
    assert_eq!(fmt(&out), out, "not idempotent");
}

#[test]
fn upsert_spread_round_trips() {
    let src = "mutation restock(rows: InvIn[]) -> ok scoped Tenant {\n  create Inventory[] from $rows on conflict (org, sku) update { ...incoming };\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn upsert_spread_with_override_keeps_position() {
    let src = "mutation restock(rows: InvIn[]) -> ok scoped Tenant {\n  create Inventory[] from $rows on conflict (org, sku) update { ...incoming, qty = qty + incoming.qty };\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn raw_query_body_reprints_byte_exactly() {
    // A single-line raw body inlines like a one-clause block; the SQL text between
    // the backticks is opaque and never re-wrapped. Idempotent.
    let got = fmt("query all()   ->  UserRow[] { raw`SELECT name FROM user` }");
    assert_eq!(
        got,
        "query all() -> UserRow[] { raw`SELECT name FROM user`; }\n"
    );
    assert_eq!(fmt(&got), got);

    // A multi-line raw body expands to a block, its interior untouched.
    let src = "query heavy(min: int) -> UserRow[] {\n  raw`SELECT u.name AS name\n      FROM user u\n      WHERE u.total >= ${min}`;\n}\n";
    let got = fmt(src);
    assert_eq!(got, src);
    assert_eq!(fmt(&got), got);
}

#[test]
fn atomic_update_expr_reprints_with_minimal_parens() {
    // An arithmetic assignment RHS reprints canonically: one space around each
    // operator, parentheses only where precedence/associativity require them.
    let got = fmt(
        "mutation adjust(id: Id, base: int, n: int) -> P {\n  update Product where (id = $id) { qty=(qty+$base)*$n-1 };\n}\n",
    );
    assert_eq!(
        got,
        "mutation adjust(id: Id, base: int, n: int) -> P {\n  update Product where (id = $id) { qty = (qty + $base) * $n - 1 };\n}\n"
    );
    assert!(based_parser::parse_file(&got, FileId(0)).is_ok());
    assert_eq!(fmt(&got), got);
}

#[test]
fn ack_return_prints_bare_ok() {
    let got = fmt("mutation purge(id: Id) -> ok   { hard delete Comment where (id = $id) }");
    assert_eq!(
        got,
        "mutation purge(id: Id) -> ok {\n  hard delete Comment where (id = $id);\n}\n"
    );
}

#[test]
fn delete_all_whole_table_wipe_reprints() {
    let hard = fmt("mutation wipe() -> ok {  hard  delete  all  Widget  }");
    assert_eq!(
        hard,
        "mutation wipe() -> ok {\n  hard delete all Widget;\n}\n"
    );
    let soft = fmt("mutation archive() -> ok {  delete all Order  }");
    assert_eq!(soft, "mutation archive() -> ok {\n  delete all Order;\n}\n");
    assert!(based_parser::parse_file(&hard, FileId(0)).is_ok());
    assert_eq!(fmt(&hard), hard);
}

#[test]
fn distinct_list_reprints_after_verb() {
    // `distinct` follows the `list` verb. A one-clause block stays inline; a three-clause
    // block breaks one clause per line, `distinct` riding the head.
    let inline =
        fmt("query regions() -> RegionName[] {  list  distinct City where (region = $r); }");
    assert_eq!(
        inline,
        "query regions() -> RegionName[] { list distinct City where (region = $r); }\n"
    );
    let block = fmt("query regions() -> RegionName[] { list distinct City where (region = $r) order (region) page (20) offset; }");
    assert_eq!(
        block,
        "query regions() -> RegionName[] {\n  list distinct City\n    where (region = $r)\n    order (region)\n    page (20) offset;\n}\n"
    );
    assert!(based_parser::parse_file(&block, FileId(0)).is_ok());
    assert_eq!(fmt(&block), block);
}

#[test]
fn for_update_reprints_after_clauses() {
    // `for update` is a trailing modifier after the clause list. A one-clause block stays
    // inline (the modifier rides before the `;`); a multi-clause block breaks one clause per
    // line with `for update` on its own final line taking the `;`.
    let inline =
        fmt("query lock(id) -> ProductRow {  get Product where (id = $id)  for  update ; }");
    assert_eq!(
        inline,
        "query lock(id) -> ProductRow { get Product where (id = $id) for update; }\n"
    );
    let block = fmt("query lock(max) -> ProductRow[] { list Product where (price <= $max) order (price) page (20) offset for update; }");
    assert_eq!(
        block,
        "query lock(max) -> ProductRow[] {\n  list Product\n    where (price <= $max)\n    order (price)\n    page (20) offset\n    for update;\n}\n"
    );
    assert!(based_parser::parse_file(&block, FileId(0)).is_ok());
    assert_eq!(fmt(&block), block);
}

#[test]
fn for_update_wait_modes_reprint() {
    // `for update nowait` / `for update skip locked` round-trip, inline and block.
    let nowait =
        fmt("query lock(id) -> ProductRow { get Product where (id = $id) for update nowait; }");
    assert_eq!(
        nowait,
        "query lock(id) -> ProductRow { get Product where (id = $id) for update nowait; }\n"
    );
    let skip = fmt("query lock(max) -> ProductRow[] { list Product where (price <= $max) order (price) page (20) offset for update skip locked; }");
    assert_eq!(
        skip,
        "query lock(max) -> ProductRow[] {\n  list Product\n    where (price <= $max)\n    order (price)\n    page (20) offset\n    for update skip locked;\n}\n"
    );
    assert_eq!(fmt(&skip), skip);
}

#[test]
fn aggregate_shape_and_group_by_render_canonically() {
    let src = "shape BuyerStats from Order {\n who = buyer\n orders = count()\n revenue = sum(total)\n}\nquery buyer_stats() -> BuyerStats[] {\n list Order group by (buyer) having (revenue > 100) order (revenue desc);\n}\n";
    let out = fmt(src);
    assert_eq!(
        out,
        "shape BuyerStats from Order {\n  who     = buyer\n  orders  = count()\n  revenue = sum(total)\n}\nquery buyer_stats() -> BuyerStats[] {\n  list Order\n    group by (buyer)\n    having (revenue > 100)\n    order (revenue desc);\n}\n"
    );
    // idempotent
    assert_eq!(fmt(&out), out);
}

#[test]
fn date_buckets_render_canonically() {
    let src = "shape PerWeek from User {\n week = week( created_at )\n n = count()\n}\nquery per_week() -> PerWeek[] {\n list User group by (plan,week(created_at)) having (n > 1) order (week);\n}\n";
    let out = fmt(src);
    assert_eq!(
        out,
        "shape PerWeek from User {\n  week = week(created_at)\n  n    = count()\n}\nquery per_week() -> PerWeek[] {\n  list User\n    group by (plan, week(created_at))\n    having (n > 1)\n    order (week);\n}\n"
    );
    assert_eq!(fmt(&out), out);
}

#[test]
fn upsert_reprints_conflict_clause() {
    let got = fmt(
        "mutation record_hit(path: text) -> R {\n  create Page { path=$path, hits=1 } on conflict (path) update { hits=hits+1 };\n}\n",
    );
    assert_eq!(
        got,
        "mutation record_hit(path: text) -> R {\n  create Page { path = $path, hits = 1 } on conflict (path) update { hits = hits + 1 };\n}\n"
    );
    assert!(based_parser::parse_file(&got, FileId(0)).is_ok());
    assert_eq!(fmt(&got), got);
}

#[test]
fn opaque_types_and_exotic_indexes_reprint_canonically() {
    let out = fmt(r#"Place {
id: Id
location:raw("geometry(Point,4326)")?
tags: raw({postgres:"tsvector",mariadb:"text"})?
@index location using gist
@index raw("(lower(name))")
}"#);
    assert!(
        out.contains(r#"location: raw("geometry(Point,4326)")?"#),
        "\n{out}"
    );
    assert!(
        out.contains(r#"tags:     raw({ postgres: "tsvector", mariadb: "text" })?"#),
        "\n{out}"
    );
    assert!(out.contains("@index location using gist"), "\n{out}");
    assert!(out.contains(r#"@index raw("(lower(name))")"#), "\n{out}");
    assert_eq!(fmt(&out), out, "not idempotent");
}

#[test]
fn fk_annotations_round_trip() {
    // Bare, action-carrying, reason+action, and edge/model @no_fk all reprint verbatim.
    let cases = [
        "Order {\n  org: Org @fk\n}\n",
        "Order {\n  org: Org @fk(on_delete: cascade)\n}\n",
        "Order {\n  org: Org @fk(\"orders die with their org\", on_delete: cascade, on_update: restrict)\n}\n",
        "Order {\n  org: Org @no_fk\n}\n",
        "Order {\n  org: Org @no_fk(\"legacy table\")\n}\n",
    ];
    for c in cases {
        let out = fmt(c);
        assert_eq!(out, c, "fk annotation churned");
        // Idempotent + reparses.
        assert!(
            based_parser::parse_file(&out, FileId(0)).is_ok(),
            "did not reparse:\n{out}"
        );
        assert_eq!(fmt(&out), out, "not idempotent");
    }
}

#[test]
fn computed_shape_field_reprints_with_minimal_parens() {
    // Arithmetic keeps precedence with the fewest parens; concat spaces its `||`; a
    // `case` reprints its keywords canonically. Idempotent + reparses (see the sweep test).
    assert_eq!(
        fmt("shape S from P { net=price-discount, g = (price+tax)*qty }"),
        "shape S from P {\n  net = price - discount\n  g   = (price + tax) * qty\n}\n"
    );
    assert_eq!(
        fmt(r#"shape S from P { label = brand||" "||name }"#),
        "shape S from P {\n  label = brand || \" \" || name\n}\n"
    );
    assert_eq!(
        fmt(r#"shape S from P { tier = case when price>100 then "hi" else "lo" end }"#),
        "shape S from P {\n  tier = case when price > 100 then \"hi\" else \"lo\" end\n}\n"
    );
}

#[test]
fn filter_projection_reprints_as_a_call() {
    assert_eq!(
        fmt("shape S from T { late=overdue( $before ,1), ok = active() }"),
        "shape S from T {\n  late = overdue($before, 1)\n  ok   = active()\n}\n"
    );
}

#[test]
fn composite_column_map_round_trips() {
    let src =
        "Line {\n  order: Order (column tenant_id = \"ord_tenant\", id = \"ord \\\"no\\\"\")\n}\n";
    assert_eq!(
        fmt("Line {\n order: Order (column tenant_id=\"ord_tenant\",id = \"ord \\\"no\\\"\")\n}"),
        src
    );
    assert_eq!(fmt(src), src);
}

#[test]
fn limit_clause_round_trips() {
    assert_eq!(
        fmt("query r(n: int) -> Card[] { list Run order (started_at desc) limit ($n, max 500); }"),
        "query r(n: int) -> Card[] {\n  list Run order (started_at desc) limit ($n, max 500);\n}\n"
    );
    assert_eq!(
        fmt("query t() -> Card[] { list Run limit (3); }"),
        "query t() -> Card[] { list Run limit (3); }\n"
    );
}

#[test]
fn comments_inside_a_query_block_are_kept() {
    let src = "query q() -> M[] {\n  # inside\n  list M where (id = 1) # a\n    order (id) # b\n    limit (10)\n}\n";
    let out = fmt(src);
    for c in ["# inside", "# a", "# b"] {
        assert!(out.contains(c), "{c} lost:\n{out}");
    }
    assert_eq!(fmt(&out), out, "not idempotent");
}
