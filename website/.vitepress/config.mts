// SPDX-License-Identifier: MPL-2.0
import { defineConfig } from 'vitepress';

const rawBase = process.env.VITEPRESS_BASE ?? '/gift/';
const base = rawBase.endsWith('/') ? rawBase : `${rawBase}/`;

const enSidebar = [
  {
    text: 'Tutorials',
    collapsed: false,
    items: [
      { text: 'Quickstart', link: '/docs/tutorials/QUICKSTART' },
      { text: '5-Minute Quickstart', link: '/docs/tutorials/01_five_minute_quickstart' },
      {
        text: 'Your First Verified State Machine',
        link: '/docs/tutorials/02_your_first_verified_state_machine',
      },
    ],
  },
  {
    text: 'Guides & How-To',
    collapsed: false,
    items: [
      { text: 'Authoring Idiomatic Gift', link: '/docs/guides/AUTHORING_IDIOMATIC_GIFT' },
      { text: 'Codegen & Targets', link: '/docs/guides/CODEGEN_AND_TARGETS' },
      { text: 'Testing & Diagnostics', link: '/docs/guides/TESTING_AND_DIAGNOSTICS' },
      {
        text: 'Security, Ops & Supply Chain',
        link: '/docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN',
      },
      { text: 'Polyglot Migration', link: '/docs/guides/POLYGLOT_MIGRATION' },
      { text: 'Embed Gift in Rust Cargo', link: '/docs/how-to/embed_gift_in_rust_cargo' },
    ],
  },
  {
    text: 'Reference & Concepts',
    collapsed: false,
    items: [
      { text: 'CLI Reference', link: '/docs/reference/CLI_REFERENCE' },
      { text: 'Error Code Encyclopedia', link: '/docs/reference/ERROR_CODE_ENCYCLOPEDIA' },
      { text: 'Standard Library Catalog', link: '/docs/reference/STDLIB_CATALOG' },
      { text: 'Security & Threat Model', link: '/docs/reference/SECURITY_AND_THREAT_MODEL' },
      {
        text: 'Glossary & Terminology',
        link: '/docs/reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION',
      },
      {
        text: 'Selective Control Philosophy',
        link: '/docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL',
      },
      {
        text: 'Verification & Proof Matrix',
        link: '/docs/concepts/VERIFICATION_AND_PROOF_MATRIX',
      },
    ],
  },
  {
    text: 'Clean Spec v1.0',
    collapsed: true,
    items: [
      { text: '00 · Constitution & Boundaries', link: '/spec/00_CONSTITUTION_AND_BOUNDARIES' },
      { text: '01 · Lexer, 21-Word Grammar & Fmt', link: '/spec/01_LEXER_GRAMMAR_21WORD_AND_FMT' },
      { text: '02 · Type System & Effects', link: '/spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS' },
      { text: '03 · MVS-2a Memory & Concurrency', link: '/spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY' },
      { text: '04 · GPQ-SSA IR & Algorithms', link: '/spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS' },
      { text: '05 · Direct-IR Backends & ABI', link: '/spec/05_DIRECT_IR_BACKENDS_AND_ABI' },
      { text: '06 · Verification & Wall-2 TCB', link: '/spec/06_VERIFICATION_AND_WALL2_TCB' },
      { text: '07 · Wire Protocols & ABI Seams', link: '/spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS' },
      { text: '08 · Toolchain, LSP & Pkg', link: '/spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG' },
      { text: '09 · Workspace & Execution Plan', link: '/spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN' },
    ],
  },
  {
    text: 'Architecture & Governance',
    collapsed: true,
    items: [
      { text: 'Architecture', link: '/ARCHITECTURE' },
      { text: 'Trust Boundary', link: '/TRUST_BOUNDARY' },
      { text: 'Project Status', link: '/PROJECT_STATUS' },
      { text: 'Open Gaps', link: '/OPEN_GAPS' },
      { text: 'Governance', link: '/GOVERNANCE' },
      { text: 'Security Policy', link: '/SECURITY' },
      { text: 'Stability Policy', link: '/STABILITY' },
    ],
  },
];

const zhSidebar = [
  {
    text: '快速上手与概览',
    collapsed: false,
    items: [
      { text: '首页概览', link: '/zh-CN/' },
      { text: '架构总览（EN）', link: '/ARCHITECTURE' },
      { text: '5 分钟快速开始（EN）', link: '/docs/tutorials/01_five_minute_quickstart' },
    ],
  },
  {
    text: 'Clean Spec v1.0 规范（中文译本）',
    collapsed: false,
    items: [
      {
        text: '00 · 宪法、三层边界与硬墙',
        link: '/zh-CN/spec/00_CONSTITUTION_AND_BOUNDARIES',
      },
      {
        text: '02 · 类型系统、效应与语义',
        link: '/zh-CN/spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS',
      },
      {
        text: '02 · 操作语义、成本与双模拟',
        link: '/zh-CN/spec/02_OPERATIONAL_AND_COST_SEMANTICS',
      },
      {
        text: '03 · MVS-2a 内存、线性与并发',
        link: '/zh-CN/spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY',
      },
      {
        text: '03 · 内存、并发与 ABI 模型',
        link: '/zh-CN/spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL',
      },
      {
        text: '04 · GPQ-SSA 内核 IR 与三大引擎',
        link: '/zh-CN/spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS',
      },
      {
        text: '04 · 双轨调节器与因果四元组',
        link: '/zh-CN/spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC',
      },
      {
        text: '05 · Direct-IR 后端矩阵与 ABI',
        link: '/zh-CN/spec/05_DIRECT_IR_BACKENDS_AND_ABI',
      },
      {
        text: '06 · 形式化验证与 Wall-2 TCB',
        link: '/zh-CN/spec/06_VERIFICATION_AND_WALL2_TCB',
      },
      {
        text: '07 · 线协议与 ABI 接缝',
        link: '/zh-CN/spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS',
      },
      {
        text: '08 · 工具链、测试、LSP 与包管理',
        link: '/zh-CN/spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG',
      },
      {
        text: '09 · 工作区与执行计划',
        link: '/zh-CN/spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN',
      },
    ],
  },
  {
    text: '治理与社区（中文译本）',
    collapsed: false,
    items: [
      { text: '项目治理宪章', link: '/zh-CN/GOVERNANCE' },
      { text: '参与贡献指南', link: '/zh-CN/CONTRIBUTING' },
      { text: '维护者名录', link: '/zh-CN/MAINTAINERS' },
      { text: '安全策略', link: '/zh-CN/SECURITY' },
      { text: '稳定性策略', link: '/zh-CN/STABILITY' },
      { text: '商标策略', link: '/zh-CN/TRADEMARK' },
      { text: '变更日志', link: '/zh-CN/CHANGELOG' },
      { text: '四维可证伪基准测试', link: '/zh-CN/benchmarks/README' },
      { text: '自举编译器架构', link: '/zh-CN/compiler/README' },
    ],
  },
];

export default defineConfig({
  title: 'Gift',
  description:
    'Deterministic, verifiable systems programming language with Selective Control, Three-Zone isolation, and an independent Wall-2 TCB.',
  base,
  srcDir: 'src',
  outDir: '.vitepress/dist',
  cleanUrls: true,
  appearance: true,
  lastUpdated: true,
  ignoreDeadLinks: true,

  themeConfig: {
    search: {
      provider: 'local',
      options: {
        locales: {
          'zh-CN': {
            translations: {
              button: {
                buttonText: '搜索文档',
                buttonAriaLabel: '搜索文档',
              },
              modal: {
                noResultsText: '未找到相关结果',
                resetButtonTitle: '清除查询',
                footer: {
                  selectText: '选择',
                  navigateText: '切换',
                  closeText: '关闭',
                },
              },
            },
          },
        },
      },
    },
    socialLinks: [{ icon: 'github', link: 'https://github.com/sec-platform/gift' }],
    footer: {
      message: 'Code licensed under MPL-2.0 / Apache-2.0 WITH LLVM-exception; docs under CC-BY-4.0.',
      copyright: 'Gift Language Project',
    },
  },

  locales: {
    root: {
      label: 'English',
      lang: 'en-US',
      themeConfig: {
        nav: [
          { text: 'Tutorials', link: '/docs/tutorials/QUICKSTART' },
          { text: 'Guides', link: '/docs/guides/AUTHORING_IDIOMATIC_GIFT' },
          { text: 'Reference', link: '/docs/reference/CLI_REFERENCE' },
          { text: 'Clean Spec', link: '/spec/00_CONSTITUTION_AND_BOUNDARIES' },
          {
            text: 'Live Playground',
            link: '/playground/index.html',
            target: '_self',
            rel: 'noopener',
          },
        ],
        sidebar: enSidebar,
      },
    },
    'zh-CN': {
      label: '简体中文',
      lang: 'zh-CN',
      link: '/zh-CN/',
      title: 'Gift 文档中心',
      description: '确定性、可验证的系统编程语言：选择性控制、三区隔离与独立 Wall-2 TCB。',
      themeConfig: {
        nav: [
          { text: '规范', link: '/zh-CN/spec/00_CONSTITUTION_AND_BOUNDARIES' },
          { text: '治理', link: '/zh-CN/GOVERNANCE' },
          { text: '基准', link: '/zh-CN/benchmarks/README' },
          { text: '自举', link: '/zh-CN/compiler/README' },
          {
            text: 'Live Playground',
            link: '/playground/index.html',
            target: '_self',
            rel: 'noopener',
          },
        ],
        sidebar: zhSidebar,
        outline: { label: '本页目录' },
        docFooter: { prev: '上一页', next: '下一页' },
        returnToTopLabel: '返回顶部',
        sidebarMenuLabel: '菜单',
        darkModeSwitchLabel: '主题切换',
      },
    },
  },
});
