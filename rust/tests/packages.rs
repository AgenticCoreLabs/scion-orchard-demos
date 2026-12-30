//! Links of Java, C#, Go, Ruby, JavaScript and TypeScript: small projects with every link that must be found, and with
//! the traps that must not make one (comments, strings, two files with the same name).

use orchard_graph::links::resolve_all_links;
use orchard_graph::reader::read_text;
use orchard_graph::types::{Link, Node, Reading};
use std::collections::{BTreeMap, BTreeSet};

fn all_links(files: &[(&str, &str)]) -> Vec<Link> {
    let mut nodes = BTreeMap::new();
    let mut readings: BTreeMap<String, Reading> = BTreeMap::new();
    for (path, text) in files {
        let reading = read_text(path, text);
        for p in &reading.pieces {
            assert!(p.start <= p.end && p.end <= text.len() && p.line <= p.end_line, "{path} {p:?}");
            let id = if p.qual.is_empty() { (*path).to_string() } else { p.qual.clone() };
            let id = if nodes.get(&id).is_some_and(|n: &Node| n.path != *path) { format!("{path}::{}", p.qual) } else { id };
            nodes.insert(
                id.clone(),
                Node {
                    id,
                    kind: p.kind.clone(),
                    path: (*path).to_string(),
                    qual: p.qual.clone(),
                    name: p.name.clone(),
                    line: p.line,
                    end_line: p.end_line,
                    start: p.start,
                    end: p.end,
                    sig: p.sig.clone(),
                    body: p.body,
                    exported: p.exported,
                    language: reading.language.clone(),
                    version: 1,
                    state: "read".to_string(),
                    first_change: None,
                    last_change: None,
                },
            );
        }
        readings.insert((*path).to_string(), reading);
    }
    resolve_all_links(&nodes, &readings)
}

/// The imports, calls and `extends` of a project, as "kind from -> to".
fn links(files: &[(&str, &str)]) -> BTreeSet<String> {
    all_links(files)
        .into_iter()
        .filter(|l| matches!(l.kind.as_str(), "imports" | "calls" | "extends"))
        .map(|l| format!("{} {} -> {}", l.kind, l.from, l.to))
        .collect()
}

fn check(files: &[(&str, &str)], wanted: &[&str]) {
    let got = links(files);
    let wanted: BTreeSet<String> = wanted.iter().map(ToString::to_string).collect();
    let missed: Vec<_> = wanted.difference(&got).collect();
    let extra: Vec<_> = got.difference(&wanted).collect();
    assert!(missed.is_empty() && extra.is_empty(), "missed {missed:#?}\nextra {extra:#?}");
}

#[test]
fn java_packages_stars_and_static_imports() {
    check(
        &[
            (
                "src/a/util/Text.java",
                "package a.util;\npublic class Text {\n  private Text() { }\n  public static final int MAX = 1;\n  public static String trim(String s) { return s; }\n  public static class Part { public static void cut() { } }\n}\n",
            ),
            ("src/a/util/Base.java", "package a.util;\npublic abstract class Base<T extends Comparable<T>> {\n  protected void open() throws Exception { }\n}\n"),
            (
                "src/a/app/Main.java",
                r#"package a.app;
import a.util.*;
import static a.util.Text.*;
import static a.util.Text.MAX;
import java.util.List;
/* import a.util.Nothing; */
public class Main extends Base<String> implements Runnable {
    private final Runnable r = new Runnable() { public void run() { helper(); } boolean ready() { return true; } };
    enum Color { RED(1) { int f() { return 2; } }, BLUE(2); Color(int x) { trim("e"); } int f() { return 1; } }
    public Main() { this(1); }
    Main(int n) { open(); }
    static <T> List<T> many(List<T> x) { return x; }
    boolean ready() { return "Other.go()".isEmpty(); } // Other.go()
    void helper() { Text.Part.cut(); Main.<String>many(null); Other.go(); with(1).go(); }
    Main with(int x) { return this; }
    public void run() { this.helper(); super.open(); }
}
"#,
            ),
            ("src/a/app/Other.java", "package a.app;\nnon-sealed class Other { static void go() { } }\nrecord Pair<A extends Comparable<A>, B>(A a, B b) implements a.util.Mark { }\n"),
            ("src/a/util/Mark.java", "package a.util;\npublic @interface Mark { String value() default \"x\"; }\n"),
        ],
        &[
            "imports src/a/app/Main.java -> src/a/util/Base.java",
            "imports src/a/app/Main.java -> src/a/util/Mark.java",
            "imports src/a/app/Main.java -> src/a/util/Text.java",
            "extends Main -> Base",
            "extends Pair -> Mark",
            "calls Main -> Main.helper",
            "calls Main.Color.Color -> Text.trim",
            "calls Main.Main -> Base.open",
            "calls Main.helper -> Main.many",
            "calls Main.helper -> Main.with",
            "calls Main.helper -> Other.go",
            "calls Main.helper -> Text.Part.cut",
            "calls Main.run -> Base.open",
            "calls Main.run -> Main.helper",
        ],
    );
}

#[test]
fn java_does_not_guess_between_two_files() {
    let app = "package app;\nimport lib.Twice;\nimport lib.*;\nclass App { void f() { new Twice(); Twice.go(); } }\n";
    let twice = "package lib;\npublic class Twice { public static void go() { } }\n";
    // The folder of `lib.*` is looked for from the folder of the file upwards: one/lib is
    // seen from one/, and from three/ both folders fit.
    check(&[("three/app/App.java", app), ("one/lib/Twice.java", twice), ("two/lib/Twice.java", twice)], &[]);
    // Another module of the project, with one folder that fits.
    check(
        &[("three/app/App.java", app), ("one/lib/Twice.java", twice)],
        &["imports three/app/App.java -> one/lib/Twice.java", "calls App.f -> Twice", "calls App.f -> Twice.go"],
    );
}

#[test]
fn csharp_namespaces_aliases_and_static_using() {
    check(
        &[
            (
                "Models/Item.cs",
                r#"using System;
namespace Acme.Shop.Models;
#region it's
/// Money.Round(1)
public abstract class Entity { protected void Touch() { } }
public class Item : Entity, IPriced
{
    private readonly string _name = "it's { not a block";
    public Item(string name) { _name = name; Touch(); }
    public decimal Price() { return Money.Round(1.5m); }
    public string Label => $"{_name} costs {"Money.Same(1)"} \"x\"";
}
public interface IPriced { decimal Price(); }
public record Pair<A, B>(A Left, B Right) where A : class;
"#,
            ),
            (
                "Models/Money.cs",
                "namespace Acme.Shop.Models\n{\n  public static class Money\n  {\n    public static decimal Round(decimal x) { return x; }\n    public static T Same<T>(T x) where T : struct => x;\n  }\n}\n",
            ),
            (
                "Web/Page.cs",
                r#"using static Acme.Shop.Models.Money;
using Cash = Acme.Shop.Models.Money;
namespace Acme.Shop.Web
{
    using Acme.Shop.Models;
    [Route("x")]
    public class Page
    {
        [HttpGet("/a")]
        public string Show()
        {
            var sql = @"select ""Helper.Bad(1)"" \"; // Helper.Bad(2)
            var pair = new Pair<int, string>(1, "b");
            var made = new Item("b") { };
            Round(2m);
            Cash.Same<int>(3);
            string Local(int y) { return Helper.Clean("" + y); }
            return made.Price();
        }
    }
}
"#,
            ),
            ("Helper.cs", "namespace Acme.Shop\n{\n  internal static class Helper { public static string Clean(string s) => s.Trim(); public static void Bad(int x) { } }\n}\n"),
        ],
        &[
            "imports Web/Page.cs -> Models/Item.cs",
            "imports Web/Page.cs -> Models/Money.cs",
            "extends Acme.Shop.Models.Item -> Acme.Shop.Models.Entity",
            "extends Acme.Shop.Models.Item -> Acme.Shop.Models.IPriced",
            "calls Acme.Shop.Models.Item.Item -> Acme.Shop.Models.Entity.Touch",
            "calls Acme.Shop.Models.Item.Price -> Acme.Shop.Models.Money.Round",
            "calls Acme.Shop.Web.Page.Show -> Acme.Shop.Models.Pair",
            "calls Acme.Shop.Web.Page.Show -> Acme.Shop.Models.Item",
            "calls Acme.Shop.Web.Page.Show -> Acme.Shop.Models.Money.Round",
            "calls Acme.Shop.Web.Page.Show -> Acme.Shop.Models.Money.Same",
            "calls Acme.Shop.Web.Page.Show -> Acme.Shop.Helper.Clean",
        ],
    );
}

#[test]
fn go_packages_receivers_and_embedding() {
    check(
        &[
            ("go.mod", "module example.com/shop\n"),
            // Go files in the top folder do not hide the folders below it.
            ("tools.go", "package shop\n\nfunc Off() {}\n"),
            (
                "pkg/price/price.go",
                "package price\n\nimport \"strings\"\n\n// Round(1)\ntype Table struct {\n\tBase\n\trows map[string]interface{}\n}\n\ntype Base struct{ n int }\n\nvar Default = func() int { return Of(\"a\") }\n\nfunc Of(s string) int { return Round(len(strings.TrimSpace(s))) }\n\nfunc (t *Table) Get(k string) interface{} {\n\tt.load()\n\tx := `Round(1) {`\n\treturn x\n}\n",
            ),
            ("pkg/price/round.go", "package price\n\nfunc Round(n int) int { return n }\n\nfunc (t *Table) load() {}\n\nfunc Max[T int | float64](a, b T) T { return a }\n"),
            ("pkg/price/price_test.go", "package price\n\nfunc Round2() { Round(1) }\n"),
            (
                "cmd/main.go",
                "package main\n\nimport (\n\t\"fmt\"\n\tp \"example.com/shop/pkg/price\"\n\t\"example.com/other/thing\"\n)\n\ntype view struct {\n\t*p.Table\n}\n\nfunc main() {\n\tfmt.Println(p.Of(\"a\"), p.Max[int](1, 2), p.Default())\n\trun()\n\tthing.Of(1)\n\tp.Round2()\n}\n\nfunc run() { v := view{}; v.Get(\"a\") }\n",
            ),
        ],
        &[
            "imports cmd/main.go -> pkg/price/price.go",
            "imports cmd/main.go -> pkg/price/round.go",
            "extends Table -> Base",
            "extends view -> Table",
            "calls Default -> Of",
            "calls Of -> Round",
            "calls Table.Get -> Table.load",
            "calls Round2 -> Round",
            "calls main -> Of",
            "calls main -> Max",
            "calls main -> Default",
            "calls main -> run",
        ],
    );
}

#[test]
fn ruby_required_files_modules_and_blocks() {
    check(
        &[
            (
                "lib/shop/item.rb",
                r##"# Shop::Money.round(1)
module Shop
  module Named
    def label; "#{name} end"; end
  end

  class Item
    include Named

    def initialize(name)
      @name = name if name
      touch
    end

    def self.build(name)
      item = new(name)
      item
    end

    def touch = label()
  end
end
"##,
            ),
            (
                "lib/shop/money.rb",
                "module Shop\n  class Money\n    class << self\n      def round(x)\n        case x\n        when 1 then 1\n        else x.to_i\n        end\n      end\n    end\n  end\nend\n",
            ),
            (
                "lib/shop.rb",
                r##"require "json"
require_relative "shop/item"
require_relative "shop/money"

class Special < Shop::Item
  def price
    while true do break end
    text = <<~SQL
      end end def class Shop::Money.round(9)
    SQL
    x = %w[end def] / 2
    y = text =~ /end|Shop::Money.round(1)/ ? 1 : 2
    Shop::Money.round x
  end
end

module Shop
  def self.run
    Item.build("a").price
    z = helper :go do |v|
      Money.round(v)
    end
  end
end

def helper(name)
  yield 1
end

Shop::Item.new "c"
__END__
Shop.run
"##,
            ),
        ],
        &[
            "imports lib/shop.rb -> lib/shop/item.rb",
            "imports lib/shop.rb -> lib/shop/money.rb",
            "extends Special -> Shop.Item",
            "extends Shop.Item -> Shop.Named",
            "calls Shop.Item.self.build -> Shop.Item.initialize",
            "calls Shop.Item.touch -> Shop.Named.label",
            "calls Special.price -> Shop.Money.self.round",
            "calls Shop.self.run -> Shop.Item.self.build",
            "calls Shop.self.run -> Shop.Money.self.round",
            "calls Shop.self.run -> helper",
            "calls lib/shop.rb -> Shop.Item.initialize",
        ],
    );
}

#[test]
fn broken_and_odd_text_does_not_stop_a_reader() {
    let parts = [
        "class A {", "}", "\"", "'", "/*", "*/", "//", "(", ")", "é", "@", "$\"{", "@\"", "`", "\"\"\"", "def x", "end", "<<~A\n", "%w[", "/", "\\",
        "import (", "func (", "namespace A;", "enum E {", "=>", "=", ";", "\n", " ", "a.b(", "::", "#", "?", "record R<", ">", "[", "]", "type T struct {", "class << self", "var a, b = ",
    ];
    for k in 0..4 {
        let long = "é".repeat(150);
        links(&[("a.go", &format!("var {}x = \"{long}\"\n", "a".repeat(k)))]);
        links(&[("a.java", &format!("class A{} {{ String s = \"{long}\"; void {long}() {{ {long}(); }} }}", "a".repeat(k)))]);
    }
    let mut seed = 7u64;
    for _ in 0..4000 {
        let mut text = String::new();
        for _ in 0..14 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            text.push_str(parts[(seed >> 33) as usize % parts.len()]);
        }
        for path in ["a.java", "a.cs", "a.go", "a.rb"] {
            links(&[(path, &text)]);
        }
    }
}

#[test]
fn a_big_file_is_read_in_time_that_grows_with_its_size() {
    let java: String = (0..3000).map(|i| format!("  int m{i}(int x) {{ return m{}(x) + (x > 1 ? 2 : 3); }}\n", i / 2)).collect();
    let ruby: String = (0..3000).map(|i| format!("  def m{i}(x)\n    m{}(x) if x\n  end\n", i / 2)).collect();
    let go: String = (0..3000).map(|i| format!("func (t *T) m{i}(x int) int {{\n\treturn t.m{}(x)\n}}\n", i / 2)).collect();
    let start = std::time::Instant::now();
    for (path, text) in [("A.java", format!("class A {{\n{java}}}\n")), ("a.cs", format!("class A {{\n{java}}}\n")), ("a.rb", format!("class A\n{ruby}end\n")), ("a.go", format!("package a\ntype T struct{{}}\n{go}"))] {
        assert!(links(&[(path, &text)]).len() >= 2999, "{path}");
    }
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

const PRICE: &str = "export type Money = number;\nexport function price(a: number): Money {\n  return a * 2;\n}\n";

#[test]
fn a_js_import_finds_the_typescript_file() {
    check(
        &[
            ("src/price.ts", PRICE),
            ("src/view.tsx", "export function view() {\n  return null;\n}\n"),
            ("src/tool.mts", "export function tool() {\n  return 1;\n}\n"),
            ("src/a.ts", "import { price } from \"./price.js\";\nimport { view } from './view.jsx';\nimport { tool } from \"./tool.mjs\";\nexport function a() {\n  price(1);\n  view();\n  return tool();\n}\n"),
            // The file that is really named wins over the TypeScript file beside it.
            ("lib/both.js", "export function both() {\n  return 1;\n}\n"),
            ("lib/both.ts", "export function other() {\n  return 1;\n}\n"),
            ("lib/use.ts", "import { both } from \"./both.js\";\nexport function use() {\n  return both();\n}\n"),
            // JavaScript itself does not read x.ts for x.js, and a name that fits no file is no link.
            ("src/plain.js", "import { price } from './price.js';\nimport { gone } from './gone.js';\nexport function plain() {\n  return price(gone());\n}\n"),
        ],
        &[
            "imports src/a.ts -> src/price.ts",
            "imports src/a.ts -> src/view.tsx",
            "imports src/a.ts -> src/tool.mts",
            "calls a -> price",
            "calls a -> view",
            "calls a -> tool",
            "imports lib/use.ts -> lib/both.js",
            "calls use -> both",
        ],
    );
}

#[test]
fn every_way_to_write_an_import_is_read() {
    let files = [
        ("src/price.ts", PRICE),
        ("src/shop.ts", "export default function openShop() {\n  return 1;\n}\nexport function close() {\n  return 2;\n}\n"),
        ("src/lines.ts", "import {\n  type Money, // the \"money\" from './none.js'\n  price as cost,\n} from \"./price.js\";\nexport function lines(): Money {\n  return cost(1);\n}\n"),
        ("src/only.ts", "import type { Money } from \"./price.js\";\nexport const zero: Money = 0;\n"),
        ("src/mixed.ts", "import start, { close as shut } from \"./shop.js\";\nexport function mixed() {\n  start();\n  return shut();\n}\n"),
        ("src/space.ts", "import * as shop from \"./shop.js\";\nexport function space() {\n  return shop.close();\n}\n"),
        ("src/later.ts", "export async function later() {\n  const p = await import(\"./price.js\");\n  return p;\n}\n"),
        ("src/packed.ts", "import{price}from\"./price.js\";import{close}from\"./shop.js\";\nexport function packed() {\n  return price(close());\n}\n"),
        ("src/fake.ts", "// import { price } from \"./price.js\";\nexport const text = `\nimport { price } from \"./price.js\";\n`;\n"),
    ];
    check(
        &files,
        &[
            "imports src/lines.ts -> src/price.ts",
            "calls lines -> price",
            "imports src/only.ts -> src/price.ts",
            "imports src/mixed.ts -> src/shop.ts",
            "calls mixed -> openShop",
            "calls mixed -> close",
            "imports src/space.ts -> src/shop.ts",
            "calls space -> close",
            "imports src/later.ts -> src/price.ts",
            "imports src/packed.ts -> src/price.ts",
            "imports src/packed.ts -> src/shop.ts",
            "calls packed -> price",
            "calls packed -> close",
        ],
    );
    // A line of an import list declares nothing.
    let names: Vec<_> = read_text("src/lines.ts", files[2].1).pieces.into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["lines.ts", "lines"]);
}

#[test]
fn a_name_is_followed_through_the_file_that_hands_it_on() {
    check(
        &[
            ("src/price.ts", PRICE),
            ("src/more.ts", "export function more() {\n  return 1;\n}\n"),
            ("src/index.ts", "export { price as cost } from \"./price.js\";\nexport * from \"./more.js\";\nexport * from \"./ring.js\";\n"),
            ("src/ring.ts", "export * from \"./index.js\";\n"),
            ("app/main.ts", "import { cost, more, nothing } from \"../src/index.js\";\nexport function main() {\n  nothing();\n  return cost(more());\n}\n"),
        ],
        &[
            "imports src/index.ts -> src/price.ts",
            "imports src/index.ts -> src/more.ts",
            "imports src/index.ts -> src/ring.ts",
            "imports src/ring.ts -> src/index.ts",
            "imports app/main.ts -> src/index.ts",
            "calls main -> price",
            "calls main -> more",
        ],
    );
}

#[test]
fn a_call_on_an_object_is_linked_only_as_far_as_the_name_tells() {
    let files = [
        ("src/list.ts", "export class Few {\n  push(a: number) {\n    return a;\n  }\n  settle() {\n    return 1;\n  }\n}\nexport function parse(a: string) {\n  return a;\n}\nexport function hidden() {\n  return 1;\n}\n"),
        ("src/use.ts", "import { Few, parse } from \"./list.js\";\nimport type {} from \"./types.js\";\nexport function use(few: Few, all: number[]) {\n  all.push(1);\n  JSON.parse(\"1\");\n  hidden();\n  return few.settle();\n}\nexport function read() {\n  return parse(\"1\");\n}\n"),
        ("src/types.ts", "export type T = number;\n"),
    ];
    // Not linked: `push` of an array, `JSON.parse`, and a bare name that was never imported.
    check(&files, &["imports src/use.ts -> src/list.ts", "imports src/use.ts -> src/types.ts", "calls use -> Few.settle", "calls read -> parse"]);
    // Nothing says what `few` is but the name of its method, so that link is no certain one.
    let sure: Vec<_> = all_links(&files).into_iter().filter(|l| l.kind == "calls").map(|l| (l.to, l.score)).collect();
    assert!(sure.contains(&("Few.settle".to_string(), 60)) && sure.contains(&("parse".to_string(), 100)), "{sure:?}");
}
