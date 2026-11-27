#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Mechanical LL(1) EBNF analyzer for docs/spec/ref/grammar.ebnf.

Zero external dependencies (Python 3.8+ standard library only).
Parses the EBNF grammar, computes exact NULLABLE, FIRST, and FOLLOW sets
across all productions and subexpressions via fixed-point iteration, and
verifies:
  1. Zero undefined nonterminals.
  2. Zero unreachable nonterminals from the start symbol (`Program`).
  3. Zero LL(1) FIRST/FIRST conflicts (alternations).
  4. Zero LL(1) FIRST/FOLLOW conflicts (nullable alternations, `?`, `*`, `+`).
  5. Zero forbidden `;` statement terminator terminals.

Exits 0 iff all checks pass; exits 1 otherwise.
"""

from __future__ import annotations

import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Optional, Set, Tuple


# ---------------------------------------------------------------------------
# EBNF Lexer
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class Tok:
    kind: str   # IDENT, TERM, DEF, PIPE, SEMI, LPAREN, RPAREN, QMARK, STAR, PLUS, EOF
    val: str
    line: int


def lex_ebnf(src: str) -> List[Tok]:
    tokens: List[Tok] = []
    i = 0
    n = len(src)
    line = 1
    while i < n:
        ch = src[i]
        if ch in " \t\r":
            i += 1
        elif ch == "\n":
            line += 1
            i += 1
        elif ch == "(" and i + 1 < n and src[i + 1] == "*":
            # Block comment (* ... *)
            i += 2
            depth = 1
            while i < n and depth > 0:
                if src[i] == "\n":
                    line += 1
                    i += 1
                elif src[i] == "(" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == ")":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth != 0:
                raise SyntaxError(f"Unterminated EBNF comment at line {line}")
        elif src.startswith("::=", i):
            tokens.append(Tok("DEF", "::=", line))
            i += 3
        elif ch == "|":
            tokens.append(Tok("PIPE", "|", line))
            i += 1
        elif ch == ";":
            tokens.append(Tok("SEMI", ";", line))
            i += 1
        elif ch == "(":
            tokens.append(Tok("LPAREN", "(", line))
            i += 1
        elif ch == ")":
            tokens.append(Tok("RPAREN", ")", line))
            i += 1
        elif ch == "?":
            tokens.append(Tok("QMARK", "?", line))
            i += 1
        elif ch == "*":
            tokens.append(Tok("STAR", "*", line))
            i += 1
        elif ch == "+":
            tokens.append(Tok("PLUS", "+", line))
            i += 1
        elif ch in ("'", '"'):
            quote = ch
            start_line = line
            i += 1
            buf: List[str] = []
            while i < n and src[i] != quote:
                if src[i] == "\\" and i + 1 < n:
                    buf.append(src[i + 1])
                    i += 2
                else:
                    if src[i] == "\n":
                        line += 1
                    buf.append(src[i])
                    i += 1
            if i >= n:
                raise SyntaxError(f"Unterminated string literal at line {start_line}")
            i += 1
            tokens.append(Tok("TERM", "".join(buf), start_line))
        elif ch.isalpha() or ch == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            tokens.append(Tok("IDENT", src[i:j], line))
            i = j
        else:
            raise SyntaxError(f"Unexpected character {ch!r} at line {line}")
    tokens.append(Tok("EOF", "", line))
    return tokens


# ---------------------------------------------------------------------------
# EBNF AST
# ---------------------------------------------------------------------------

class Node:
    pass


@dataclass(frozen=True)
class Empty(Node):
    pass


@dataclass(frozen=True)
class Term(Node):
    val: str


@dataclass(frozen=True)
class NonTerm(Node):
    name: str


@dataclass(frozen=True)
class Seq(Node):
    items: Tuple[Node, ...]


@dataclass(frozen=True)
class Alt(Node):
    branches: Tuple[Node, ...]


@dataclass(frozen=True)
class Opt(Node):
    inner: Node


@dataclass(frozen=True)
class Star(Node):
    inner: Node


@dataclass(frozen=True)
class Plus(Node):
    inner: Node


def fmt_node(node: Node) -> str:
    if isinstance(node, Empty):
        return "ε"
    if isinstance(node, Term):
        return repr(node.val)
    if isinstance(node, NonTerm):
        return node.name
    if isinstance(node, Seq):
        return " ".join(fmt_node(x) for x in node.items)
    if isinstance(node, Alt):
        return "(" + " | ".join(fmt_node(b) for b in node.branches) + ")"
    if isinstance(node, Opt):
        return f"({fmt_node(node.inner)})?"
    if isinstance(node, Star):
        return f"({fmt_node(node.inner)})*"
    if isinstance(node, Plus):
        return f"({fmt_node(node.inner)})+"
    return str(node)


# ---------------------------------------------------------------------------
# EBNF Parser
# ---------------------------------------------------------------------------

class Parser:
    def __init__(self, tokens: List[Tok]) -> None:
        self.tokens = tokens
        self.pos = 0

    def peek(self) -> Tok:
        return self.tokens[self.pos]

    def eat(self, kind: str) -> Tok:
        tok = self.peek()
        if tok.kind != kind:
            raise SyntaxError(
                f"Line {tok.line}: expected {kind}, got {tok.kind} ({tok.val!r})"
            )
        self.pos += 1
        return tok

    def parse_grammar(self) -> Dict[str, Tuple[int, Node]]:
        rules: Dict[str, Tuple[int, Node]] = {}
        while self.peek().kind != "EOF":
            lhs = self.eat("IDENT")
            self.eat("DEF")
            rhs = self.parse_alt()
            self.eat("SEMI")
            if lhs.val in rules:
                raise SyntaxError(
                    f"Line {lhs.line}: duplicate production for {lhs.val!r}"
                )
            rules[lhs.val] = (lhs.line, rhs)
        return rules

    def parse_alt(self) -> Node:
        branches = [self.parse_seq()]
        while self.peek().kind == "PIPE":
            self.eat("PIPE")
            branches.append(self.parse_seq())
        return branches[0] if len(branches) == 1 else Alt(tuple(branches))

    def parse_seq(self) -> Node:
        items: List[Node] = []
        while self.peek().kind in ("IDENT", "TERM", "LPAREN"):
            items.append(self.parse_postfix())
        if not items:
            return Empty()
        return items[0] if len(items) == 1 else Seq(tuple(items))

    def parse_postfix(self) -> Node:
        atom = self.parse_atom()
        while self.peek().kind in ("QMARK", "STAR", "PLUS"):
            k = self.peek().kind
            self.pos += 1
            if k == "QMARK":
                atom = Opt(atom)
            elif k == "STAR":
                atom = Star(atom)
            else:
                atom = Plus(atom)
        return atom

    def parse_atom(self) -> Node:
        tok = self.peek()
        if tok.kind == "TERM":
            self.pos += 1
            return Term(tok.val)
        if tok.kind == "IDENT":
            self.pos += 1
            return NonTerm(tok.val)
        if tok.kind == "LPAREN":
            self.eat("LPAREN")
            inner = self.parse_alt()
            self.eat("RPAREN")
            return inner
        raise SyntaxError(f"Line {tok.line}: unexpected token {tok.kind} ({tok.val!r})")


# ---------------------------------------------------------------------------
# LL(1) Analyzer (NULLABLE, FIRST, FOLLOW & Conflict Checks)
# ---------------------------------------------------------------------------

def collect_refs(node: Node, nonterms: Set[str], terms: Set[str]) -> None:
    if isinstance(node, Term):
        terms.add(node.val)
    elif isinstance(node, NonTerm):
        nonterms.add(node.name)
    elif isinstance(node, Seq):
        for item in node.items:
            collect_refs(item, nonterms, terms)
    elif isinstance(node, Alt):
        for br in node.branches:
            collect_refs(br, nonterms, terms)
    elif isinstance(node, (Opt, Star, Plus)):
        collect_refs(node.inner, nonterms, terms)


def compute_nullable_and_first(
    rules: Dict[str, Tuple[int, Node]],
) -> Tuple[Dict[str, bool], Dict[str, Set[str]]]:
    nullable: Dict[str, bool] = {nt: False for nt in rules}
    first: Dict[str, Set[str]] = {nt: set() for nt in rules}

    def eval_node(node: Node) -> Tuple[bool, Set[str]]:
        if isinstance(node, Empty):
            return True, set()
        if isinstance(node, Term):
            return False, {node.val}
        if isinstance(node, NonTerm):
            return nullable.get(node.name, False), set(first.get(node.name, set()))
        if isinstance(node, Seq):
            acc_first: Set[str] = set()
            all_null = True
            for item in node.items:
                item_null, item_first = eval_node(item)
                acc_first |= item_first
                if not item_null:
                    all_null = False
                    break
            return all_null, acc_first
        if isinstance(node, Alt):
            acc_first = set()
            any_null = False
            for br in node.branches:
                br_null, br_first = eval_node(br)
                acc_first |= br_first
                if br_null:
                    any_null = True
            return any_null, acc_first
        if isinstance(node, (Opt, Star)):
            _, inner_first = eval_node(node.inner)
            return True, inner_first
        if isinstance(node, Plus):
            return eval_node(node.inner)
        raise AssertionError(f"Unknown node: {node}")

    changed = True
    while changed:
        changed = False
        for nt, (_, rhs) in rules.items():
            n_val, f_val = eval_node(rhs)
            if n_val and not nullable[nt]:
                nullable[nt] = True
                changed = True
            before = len(first[nt])
            first[nt] |= f_val
            if len(first[nt]) != before:
                changed = True

    return nullable, first


def node_null_first(
    node: Node,
    nullable: Dict[str, bool],
    first: Dict[str, Set[str]],
) -> Tuple[bool, Set[str]]:
    if isinstance(node, Empty):
        return True, set()
    if isinstance(node, Term):
        return False, {node.val}
    if isinstance(node, NonTerm):
        return nullable.get(node.name, False), set(first.get(node.name, set()))
    if isinstance(node, Seq):
        acc: Set[str] = set()
        all_null = True
        for item in node.items:
            n_val, f_val = node_null_first(item, nullable, first)
            acc |= f_val
            if not n_val:
                all_null = False
                break
        return all_null, acc
    if isinstance(node, Alt):
        acc = set()
        any_null = False
        for br in node.branches:
            n_val, f_val = node_null_first(br, nullable, first)
            acc |= f_val
            if n_val:
                any_null = True
        return any_null, acc
    if isinstance(node, (Opt, Star)):
        _, f_val = node_null_first(node.inner, nullable, first)
        return True, f_val
    if isinstance(node, Plus):
        return node_null_first(node.inner, nullable, first)
    raise AssertionError(f"Unknown node: {node}")


def compute_follow(
    rules: Dict[str, Tuple[int, Node]],
    start_symbol: str,
    nullable: Dict[str, bool],
    first: Dict[str, Set[str]],
) -> Dict[str, Set[str]]:
    follow: Dict[str, Set[str]] = {nt: set() for nt in rules}
    follow[start_symbol].add("$")

    def propagate(node: Node, ctx_follow: Set[str]) -> bool:
        changed = False
        if isinstance(node, NonTerm):
            if node.name in follow:
                before = len(follow[node.name])
                follow[node.name] |= ctx_follow
                if len(follow[node.name]) != before:
                    changed = True
        elif isinstance(node, Seq):
            suffix_follow = set(ctx_follow)
            for item in reversed(node.items):
                if propagate(item, suffix_follow):
                    changed = True
                n_val, f_val = node_null_first(item, nullable, first)
                if n_val:
                    suffix_follow = suffix_follow | f_val
                else:
                    suffix_follow = set(f_val)
        elif isinstance(node, Alt):
            for br in node.branches:
                if propagate(br, ctx_follow):
                    changed = True
        elif isinstance(node, Opt):
            if propagate(node.inner, ctx_follow):
                changed = True
        elif isinstance(node, (Star, Plus)):
            _, inner_first = node_null_first(node.inner, nullable, first)
            loop_follow = ctx_follow | inner_first
            if propagate(node.inner, loop_follow):
                changed = True
        return changed

    changed = True
    while changed:
        changed = False
        for nt, (_, rhs) in rules.items():
            if propagate(rhs, follow[nt]):
                changed = True

    return follow


def check_ll1_conflicts(
    rules: Dict[str, Tuple[int, Node]],
    nullable: Dict[str, bool],
    first: Dict[str, Set[str]],
    follow: Dict[str, Set[str]],
) -> List[str]:
    conflicts: List[str] = []

    def visit(nt: str, line: int, node: Node, ctx_follow: Set[str]) -> None:
        if isinstance(node, Seq):
            suffix_follow = set(ctx_follow)
            for item in reversed(node.items):
                visit(nt, line, item, suffix_follow)
                n_val, f_val = node_null_first(item, nullable, first)
                if n_val:
                    suffix_follow = suffix_follow | f_val
                else:
                    suffix_follow = set(f_val)
        elif isinstance(node, Alt):
            branch_info: List[Tuple[int, Node, bool, Set[str]]] = []
            for idx, br in enumerate(node.branches):
                b_null, b_first = node_null_first(br, nullable, first)
                branch_info.append((idx, br, b_null, b_first))
            # 1. Pairwise FIRST/FIRST conflicts
            for i in range(len(branch_info)):
                for j in range(i + 1, len(branch_info)):
                    _, br_i, null_i, first_i = branch_info[i]
                    _, br_j, null_j, first_j = branch_info[j]
                    overlap = first_i & first_j
                    if overlap:
                        conflicts.append(
                            f"{nt} (line {line}): FIRST/FIRST conflict on {sorted(overlap)} "
                            f"between `{fmt_node(br_i)}` and `{fmt_node(br_j)}`"
                        )
                    if null_i and null_j:
                        conflicts.append(
                            f"{nt} (line {line}): multiple nullable branches "
                            f"`{fmt_node(br_i)}` and `{fmt_node(br_j)}`"
                        )
            # 2. Nullable branch FIRST/FOLLOW conflicts
            nullable_branches = [b for b in branch_info if b[2]]
            if nullable_branches:
                for idx, br, b_null, b_first in branch_info:
                    if not b_null:
                        overlap = b_first & ctx_follow
                        if overlap:
                            conflicts.append(
                                f"{nt} (line {line}): FIRST/FOLLOW conflict on {sorted(overlap)} "
                                f"in nullable alternation `{fmt_node(node)}` (branch `{fmt_node(br)}`)"
                            )
            # Recurse into each branch
            for br in node.branches:
                visit(nt, line, br, ctx_follow)
        elif isinstance(node, Opt):
            in_null, in_first = node_null_first(node.inner, nullable, first)
            if in_null:
                conflicts.append(
                    f"{nt} (line {line}): nullable body inside `?` in `{fmt_node(node)}`"
                )
            overlap = in_first & ctx_follow
            if overlap:
                conflicts.append(
                    f"{nt} (line {line}): FIRST/FOLLOW conflict on {sorted(overlap)} "
                    f"in optional `{fmt_node(node)}`"
                )
            visit(nt, line, node.inner, ctx_follow)
        elif isinstance(node, (Star, Plus)):
            in_null, in_first = node_null_first(node.inner, nullable, first)
            if in_null:
                conflicts.append(
                    f"{nt} (line {line}): nullable body inside loop `{fmt_node(node)}`"
                )
            overlap = in_first & ctx_follow
            if overlap:
                conflicts.append(
                    f"{nt} (line {line}): FIRST/FOLLOW conflict on {sorted(overlap)} "
                    f"in repetition `{fmt_node(node)}`"
                )
            visit(nt, line, node.inner, ctx_follow | in_first)

    for nt, (line, rhs) in rules.items():
        visit(nt, line, rhs, follow[nt])

    return conflicts


def find_reachable(rules: Dict[str, Tuple[int, Node]], start_symbol: str) -> Set[str]:
    visited: Set[str] = set()
    stack = [start_symbol]
    while stack:
        cur = stack.pop()
        if cur in visited or cur not in rules:
            continue
        visited.add(cur)
        nts: Set[str] = set()
        ts: Set[str] = set()
        collect_refs(rules[cur][1], nts, ts)
        for nxt in nts:
            if nxt not in visited:
                stack.append(nxt)
    return visited


def main() -> int:
    repo_root = Path(__file__).resolve().parent.parent
    grammar_path = (
        Path(sys.argv[1])
        if len(sys.argv) > 1
        else repo_root / "docs" / "spec" / "ref" / "grammar.ebnf"
    )
    if not grammar_path.is_file():
        print(f"[FAIL] Grammar file not found: {grammar_path}", file=sys.stderr)
        return 1

    src = grammar_path.read_text(encoding="utf-8")
    tokens = lex_ebnf(src)
    rules = Parser(tokens).parse_grammar()

    start_symbol = next(iter(rules.keys()))
    defined = set(rules.keys())
    referenced: Set[str] = set()
    terminals: Set[str] = set()
    for _, rhs in rules.values():
        collect_refs(rhs, referenced, terminals)

    undefined = sorted(referenced - defined)
    reachable = find_reachable(rules, start_symbol)
    unreachable = sorted(defined - reachable)
    has_semicolon = ";" in terminals

    nullable, first = compute_nullable_and_first(rules)
    follow = compute_follow(rules, start_symbol, nullable, first)
    conflicts = check_ll1_conflicts(rules, nullable, first, follow)

    print(f"Grammar file       : {grammar_path.relative_to(repo_root) if grammar_path.is_relative_to(repo_root) else grammar_path}")
    print(f"Start symbol       : {start_symbol}")
    print(f"Productions        : {len(rules)}")
    print(f"Terminals          : {len(terminals)}")
    print(f"Undefined nonterms : {len(undefined)}")
    print(f"Unreachable rules  : {len(unreachable)}")
    print(f"Forbidden ';' term : {int(has_semicolon)}")
    print(f"LL(1) conflicts    : {len(conflicts)}")

    failed = False
    if undefined:
        failed = True
        print("\n[FAIL] Undefined nonterminals:")
        for u in undefined:
            print(f"  - {u}")
    if unreachable:
        failed = True
        print("\n[FAIL] Unreachable nonterminals:")
        for u in unreachable:
            print(f"  - {u}")
    if has_semicolon:
        failed = True
        print("\n[FAIL] Forbidden ';' terminal found in grammar.")
    if conflicts:
        failed = True
        print("\n[FAIL] LL(1) conflicts:")
        for c in conflicts:
            print(f"  - {c}")

    if not failed:
        print("\n[PASS] Closed LL(1) grammar verified: 0 undefined nonterminals, 0 unreachable rules, 0 LL(1) conflicts.")
        return 0
    return 1


if __name__ == "__main__":
    sys.exit(main())
