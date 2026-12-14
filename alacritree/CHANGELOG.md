# Changelog

## [0.17.1](https://github.com/alacritree/alacritree/compare/v0.17.0...v0.17.1) (2026-12-14)


### Bug Fixes

* **subagents:** show live sub-agents as a tree ([#514](https://github.com/alacritree/alacritree/issues/514)) ([30c85f1](https://github.com/alacritree/alacritree/commit/30c85f1d71e489104ae0ed5119cc0730c3499103)), closes [#513](https://github.com/alacritree/alacritree/issues/513)
* **wsl:** recover when the WSL helper never starts ([#518](https://github.com/alacritree/alacritree/issues/518)) ([fff97bf](https://github.com/alacritree/alacritree/commit/fff97bf6a36944c19dc4027218af171baf75f42a))

## [0.17.0](https://github.com/alacritree/alacritree/compare/v0.16.0...v0.17.0) (2026-12-05)


### Features

* **herdr-core:** share sessions with herdr-app ([#492](https://github.com/alacritree/alacritree/issues/492)) ([904baf7](https://github.com/alacritree/alacritree/commit/904baf70085d72758676deffa3600e4f4b5ddf2d))
* **hooks:** support Antigravity's agy CLI ([#501](https://github.com/alacritree/alacritree/issues/501)) ([caa9223](https://github.com/alacritree/alacritree/commit/caa92235ae99d3f302e13d5a078223a939363718))
* **wsl:** ignore distros listed in config ([#495](https://github.com/alacritree/alacritree/issues/495)) ([227e19d](https://github.com/alacritree/alacritree/commit/227e19d732cf90790f488f8596187b4bc761ec06))


### Bug Fixes

* **git:** list linked worktrees in name order ([#502](https://github.com/alacritree/alacritree/issues/502)) ([da40209](https://github.com/alacritree/alacritree/commit/da402090e218a455824411af30e936c1661de10d))
* **herdr-core:** adopt after WSL worktree discovery ([#497](https://github.com/alacritree/alacritree/issues/497)) ([263786f](https://github.com/alacritree/alacritree/commit/263786f1157d8d1edd48295008bc119075a53e14))
* **herdr-core:** keep a herdr-app terminal where it started [1] ([#488](https://github.com/alacritree/alacritree/issues/488)) ([b67bf90](https://github.com/alacritree/alacritree/commit/b67bf90a05080a7b061d96836e4b1ebf794626e5))
* **herdr-core:** keep a session's id across restarts ([#494](https://github.com/alacritree/alacritree/issues/494)) ([3c1e306](https://github.com/alacritree/alacritree/commit/3c1e306a8ac81a4d35e275a4c9b4cf029b2e532d))
* **herdr-core:** list foreign terminals of every side ([#498](https://github.com/alacritree/alacritree/issues/498)) ([068d20a](https://github.com/alacritree/alacritree/commit/068d20a34d009132a6ad364809e36c2d942258cf))
* **release:** build without the vendored alacritty, macOS on arm only ([#507](https://github.com/alacritree/alacritree/issues/507)) ([32e07b2](https://github.com/alacritree/alacritree/commit/32e07b2d78e7d0a59246da69ba4328d627716cf5))
* **sidebar:** spell a WSL cwd the distro way ([988ae32](https://github.com/alacritree/alacritree/commit/988ae327083c35f20323c77cdb4214731e417e00))
* **vt:** support left/right margins (DECLRMM) ([#505](https://github.com/alacritree/alacritree/issues/505)) ([4dcb202](https://github.com/alacritree/alacritree/commit/4dcb20213a8428389fe57d5225f6ad67f9c9312d))

## [0.16.0](https://github.com/alacritree/alacritree/compare/v0.15.0...v0.16.0) (2026-11-08)


### ⚠ BREAKING CHANGES

* **vt:** [integrations.claude] terminal_bell is gone, and new worktrees no longer get a .claude/settings.local.json from alacritree.

### Features

* **herdr-core:** keep sessions across quit ([8dc5b29](https://github.com/alacritree/alacritree/commit/8dc5b2992638f021db260f1477b61bb04996aacd))
* **herdr-core:** keep WSL distros alive after quit ([#473](https://github.com/alacritree/alacritree/issues/473)) ([91e5395](https://github.com/alacritree/alacritree/commit/91e539597ecc6439d13cbd259412aa7f890f2c01))
* **herdr-core:** list and attach foreign panes ([65d56b3](https://github.com/alacritree/alacritree/commit/65d56b3baea30bbf0d37492ffd07833675405193))
* **herdr-core:** offer to install hc where it is missing ([#472](https://github.com/alacritree/alacritree/issues/472)) ([1d6f585](https://github.com/alacritree/alacritree/commit/1d6f585162698579cc82efba469f6dc31c7c95b5))
* **herdr-core:** reach a core where hc does not look [1] ([e832005](https://github.com/alacritree/alacritree/commit/e83200556fdb7f7b13e046efc88512dde9561735))
* **herdr-core:** reconnect sessions after a dropped connection ([63692ef](https://github.com/alacritree/alacritree/commit/63692ef9a2607be61e2f5c540e0c829417c083a2))
* **herdr-core:** run new sessions in the core ([cb09917](https://github.com/alacritree/alacritree/commit/cb099171129c0dce07f3806400c3d53ac89bb2f5))
* **herdr-core:** run sessions in WSL distro cores [1] ([7573316](https://github.com/alacritree/alacritree/commit/7573316b382deb38b43ed147f28f0188f9644c3a))
* **sidebar:** list sub-agents under their session ([#467](https://github.com/alacritree/alacritree/issues/467)) ([419ca3c](https://github.com/alacritree/alacritree/commit/419ca3c949d334a523566c991d7abee0b43257e6)), closes [#441](https://github.com/alacritree/alacritree/issues/441)
* **sidebar:** list sub-agents under WSL sessions [5] ([8e463f0](https://github.com/alacritree/alacritree/commit/8e463f066e373a801484f6efb5e953807b8e2a00))
* **vt:** show OSC 7501 program status on rows and toasts ([6c7a54a](https://github.com/alacritree/alacritree/commit/6c7a54adc15f56ea11408edcd0abb7616064e208))

## [0.15.0](https://github.com/alacritree/alacritree/compare/v0.14.0...v0.15.0) (2026-11-06)


### Features

* **bindings:** cycle running agents with Shift+Alt+Up/Down ([#406](https://github.com/alacritree/alacritree/issues/406)) ([439e052](https://github.com/alacritree/alacritree/commit/439e052d5e43cdaf7664ac7ce6a917bf5071934f))
* **hooks:** route agents' worktrees through alacritree ([#409](https://github.com/alacritree/alacritree/issues/409)) ([556fea2](https://github.com/alacritree/alacritree/commit/556fea256734d023c686976eb24e0dbaf443fd8d))
* **session:** name alacritree in TERM_PROGRAM [86] ([#388](https://github.com/alacritree/alacritree/issues/388)) ([2bc925b](https://github.com/alacritree/alacritree/commit/2bc925b5bfab7990d1ada704c359cad71b0dc9df))
* **tasks:** watch a WSL replica for changes ([#424](https://github.com/alacritree/alacritree/issues/424)) ([8533a91](https://github.com/alacritree/alacritree/commit/8533a917c2befd2678f0e3c74756b09e2290089e))
* **ui:** draw kitty graphics protocol images [87] ([#390](https://github.com/alacritree/alacritree/issues/390)) ([4f8b1bf](https://github.com/alacritree/alacritree/commit/4f8b1bf85e79233ab3b020b0785409bb303f4a76))
* **ui:** draw kitty unicode placeholder images [89] ([#395](https://github.com/alacritree/alacritree/issues/395)) ([ae516f9](https://github.com/alacritree/alacritree/commit/ae516f9bc4f7d936896b15d82edaaf1d224c1657))
* **ui:** draw sixel images [88] ([#394](https://github.com/alacritree/alacritree/issues/394)) ([63b36b4](https://github.com/alacritree/alacritree/commit/63b36b4ac59d0b5ad9c0443173bc438dc253df90))
* **ui:** show kitty images in WSL panes [90] ([#397](https://github.com/alacritree/alacritree/issues/397)) ([4b67305](https://github.com/alacritree/alacritree/commit/4b673058be282cf403dc520eaffaa885c46f8143))
* **vt:** handle OSC codes that need no grid [85] ([#383](https://github.com/alacritree/alacritree/issues/383)) ([e0faca4](https://github.com/alacritree/alacritree/commit/e0faca446164ffcf2c0aec050cb171ccf97d0155))
* **worktree:** add temporary worktrees for agents ([#426](https://github.com/alacritree/alacritree/issues/426)) ([f37d214](https://github.com/alacritree/alacritree/commit/f37d21477ee5344124c8eb56b326d3bd34f6085c))


### Bug Fixes

* **ci:** move macOS off macos-14 and settle a racy tasks test ([#427](https://github.com/alacritree/alacritree/issues/427)) ([1fd5f49](https://github.com/alacritree/alacritree/commit/1fd5f49565698a8fbf27d784de9093519b0f5775))
* **sidebar:** step every loader on one wall-clock beat ([#405](https://github.com/alacritree/alacritree/issues/405)) ([6c5e5e3](https://github.com/alacritree/alacritree/commit/6c5e5e30ce980eae177654f75223c14b274c34f8))
* **tasks:** build the task sections once ([#422](https://github.com/alacritree/alacritree/issues/422)) ([3c5324a](https://github.com/alacritree/alacritree/commit/3c5324a62781e8df54d57d4e8eb3c0f0edefa697))
* **tasks:** create a missing taskrc in task setup ([#408](https://github.com/alacritree/alacritree/issues/408)) ([38b09ec](https://github.com/alacritree/alacritree/commit/38b09ec999ee0f5ff05aad289c8693c64609eb7c))
* **tasks:** list only the workspace subtree ([#421](https://github.com/alacritree/alacritree/issues/421)) ([5d3b011](https://github.com/alacritree/alacritree/commit/5d3b011d23b1d8a4dc0d2dd5ce85c8ecfee9d3fa))
* **tasks:** read the task store only when it changes ([#423](https://github.com/alacritree/alacritree/issues/423)) ([0dcb09b](https://github.com/alacritree/alacritree/commit/0dcb09b0b30b6cbd3c7d4e8232b000fb1678c6cb))

## [0.14.0](https://github.com/alacritree/alacritree/compare/v0.13.0...v0.14.0) (2026-09-28)


### Features

* **config:** set the scratchpad and tasks font sizes [77] ([#364](https://github.com/alacritree/alacritree/issues/364)) ([d05f4d0](https://github.com/alacritree/alacritree/commit/d05f4d0606bc2e89974a65b0d1194e2af35559ce))
* **hooks:** turn the Claude bell into a hook ([#367](https://github.com/alacritree/alacritree/issues/367)) ([6a91556](https://github.com/alacritree/alacritree/commit/6a91556d3dd00de0ce5ad2d24a200f02f65efedf))
* **tasks:** cache, reorder and delete in the tasks tab [67] ([#299](https://github.com/alacritree/alacritree/issues/299)) ([f717f48](https://github.com/alacritree/alacritree/commit/f717f48470d200059872eebd5e3d8421870e4a6f))
* **tasks:** filter and toggle the sidebar tasks [82] ([#372](https://github.com/alacritree/alacritree/issues/372)) ([8340183](https://github.com/alacritree/alacritree/commit/8340183c7e1a6980af79e863961263010a22a0ad))
* **tasks:** fold sub-tasks and sections from chevrons [65] ([#296](https://github.com/alacritree/alacritree/issues/296)) ([3debc19](https://github.com/alacritree/alacritree/commit/3debc196b2c860f857928d466d93192b5df7810b))
* **tasks:** select tasks and delete them together ([#361](https://github.com/alacritree/alacritree/issues/361)) ([3770d93](https://github.com/alacritree/alacritree/commit/3770d93d2280b139e07a61e42e89fa1925eaa035))
* **tasks:** show task progress in a sidebar ([#370](https://github.com/alacritree/alacritree/issues/370)) ([acc84f9](https://github.com/alacritree/alacritree/commit/acc84f929d9511b353a993535dd78062cee057ea))
* **tasks:** split a pasted list into one task per line [76] ([#362](https://github.com/alacritree/alacritree/issues/362)) ([26f3ee4](https://github.com/alacritree/alacritree/commit/26f3ee47f9c697492d3de17839fc0f4d242a9ee9))
* **tasks:** wrap a long task while it is typed ([#357](https://github.com/alacritree/alacritree/issues/357)) ([ad392be](https://github.com/alacritree/alacritree/commit/ad392be532a57521cf1f24e7d7e17876931e63ce))
* **ui:** add interactive component catalog ([#375](https://github.com/alacritree/alacritree/issues/375)) ([befb090](https://github.com/alacritree/alacritree/commit/befb0903ac977e866947778f536bcabbb7e356be))
* **ui:** return to the session a tab opened over [68] ([#300](https://github.com/alacritree/alacritree/issues/300)) ([d324ef4](https://github.com/alacritree/alacritree/commit/d324ef4b0dace8ff47317e54b043da76f8937802))
* **ui:** show background activity in a status row [83] ([#373](https://github.com/alacritree/alacritree/issues/373)) ([17e6070](https://github.com/alacritree/alacritree/commit/17e6070ff148c1646e2f9c713488bea39fea8521))


### Bug Fixes

* **session:** read Claude Code's half-circle title spinner as working ([#376](https://github.com/alacritree/alacritree/issues/376)) ([780523a](https://github.com/alacritree/alacritree/commit/780523a4d4a8ee8b24fb12553e3b1793ce4cf05e))
* **tasks:** repo scope matches git's repo name [66] ([#298](https://github.com/alacritree/alacritree/issues/298)) ([eb383a9](https://github.com/alacritree/alacritree/commit/eb383a9bc7f31b784a33716f6dda8d365acca450))
* **ui:** detached filter, review button, sidebar centering [64] ([#295](https://github.com/alacritree/alacritree/issues/295)) ([2491124](https://github.com/alacritree/alacritree/commit/24911248e36471d20de479149b0990f7147cf0bd))
* **ui:** pad git panel rows, clear the scroll bar ([#358](https://github.com/alacritree/alacritree/issues/358)) ([2fa42ac](https://github.com/alacritree/alacritree/commit/2fa42acbfdbb8a739671e9088c1fe171d44a2808)), closes [#349](https://github.com/alacritree/alacritree/issues/349)
* **worktree:** run removal hooks when pruning [79] ([#366](https://github.com/alacritree/alacritree/issues/366)) ([6d63c6b](https://github.com/alacritree/alacritree/commit/6d63c6b88962c56687e3d0211b46c52ad6ef9ae5))


### Performance Improvements

* **gh:** batch WSL checkouts in the PR refresh [84] ([#380](https://github.com/alacritree/alacritree/issues/380)) ([84ec659](https://github.com/alacritree/alacritree/commit/84ec659a5ea98bd0f9d0277d3fdbdaab0dea0087))
* **render:** draw the terminal grid only on the GPU [70] ([#352](https://github.com/alacritree/alacritree/issues/352)) ([c651372](https://github.com/alacritree/alacritree/commit/c651372ec421756dbc18042475dd0e9de45bc595))

## [0.13.0](https://github.com/alacritree/alacritree/compare/v0.12.0...v0.13.0) (2026-09-22)


### Features

* **cli:** resolve project refresh from a path, add --all ([#225](https://github.com/alacritree/alacritree/issues/225)) ([f051b77](https://github.com/alacritree/alacritree/commit/f051b774df3fcf4b65030b5a776404fc80b657ef))
* **cursor:** blink the cursor and hollow it unfocused [43] ([#264](https://github.com/alacritree/alacritree/issues/264)) ([2032106](https://github.com/alacritree/alacritree/commit/20321064f8bf8d4d643b829ffd3998f97f6e7c27))
* **cursor:** smear the cursor to its new cell ([#263](https://github.com/alacritree/alacritree/issues/263)) ([42b220e](https://github.com/alacritree/alacritree/commit/42b220eaaff53811fc1ad5d7085496fb14f9c416))
* **diff:** choose the diff pane viewer [23] ([#233](https://github.com/alacritree/alacritree/issues/233)) ([3b28b0e](https://github.com/alacritree/alacritree/commit/3b28b0ed5e729ecf6fafbff8ccf5f530a1048853))
* **integrations:** add zellij multiplexer [32] ([#251](https://github.com/alacritree/alacritree/issues/251)) ([42d8ccb](https://github.com/alacritree/alacritree/commit/42d8ccb250ef81b179b22faeb8b225eeaae12ed8))
* **ipc:** attach multiplexer panes without focus [29] ([#239](https://github.com/alacritree/alacritree/issues/239)) ([17132cb](https://github.com/alacritree/alacritree/commit/17132cb95de39699c3d9950ad79e0b41f8d33cb9))
* **mouse:** hide the pointer while typing ([#262](https://github.com/alacritree/alacritree/issues/262)) ([0a6fa2c](https://github.com/alacritree/alacritree/commit/0a6fa2cfd5497bb218e6b96ef88b5705b55efd63))
* **sidebar:** show done and unknown agent states [45] ([#271](https://github.com/alacritree/alacritree/issues/271)) ([9896188](https://github.com/alacritree/alacritree/commit/9896188e5a19833e28a0943b7b809b6f18008d25))
* **tasks:** track tasks in taskwarrior [49] ([#276](https://github.com/alacritree/alacritree/issues/276)) ([ef7de57](https://github.com/alacritree/alacritree/commit/ef7de57b02bf61896e138b3d5da9c3f9eac183ca))
* **wsl:** keep a warm spare terminal per distro [53] ([#281](https://github.com/alacritree/alacritree/issues/281)) ([13e03cd](https://github.com/alacritree/alacritree/commit/13e03cddec73ab14d0646a89ac3f38ed267a0f12))


### Bug Fixes

* **herdr:** attach every pane in the background ([#277](https://github.com/alacritree/alacritree/issues/277)) ([a310241](https://github.com/alacritree/alacritree/commit/a310241236bc67fe22c22f6b48182f4e0dbbb3a8)), closes [#124](https://github.com/alacritree/alacritree/issues/124)
* **herdr:** keep the WSL herdr link up under load [51] ([#278](https://github.com/alacritree/alacritree/issues/278)) ([2a02778](https://github.com/alacritree/alacritree/commit/2a02778806e6d3de55dc966def4f30f259db8d5e))
* **herdr:** restore WSL pane navigation [28] ([#238](https://github.com/alacritree/alacritree/issues/238)) ([d48ddb8](https://github.com/alacritree/alacritree/commit/d48ddb85afc5d83a15cb0d83cc5681eb9632f46d))
* **modal:** ignore keys aimed at the frame before it ([#268](https://github.com/alacritree/alacritree/issues/268)) ([2869d7e](https://github.com/alacritree/alacritree/commit/2869d7e6909c4b0ba4b42f4970ac7cf0d12facc3))
* **session:** forward focus keys to zellij and herdr ([#232](https://github.com/alacritree/alacritree/issues/232)) ([c6602ad](https://github.com/alacritree/alacritree/commit/c6602ad0740d736a0c7880ba569afd9da49a49a7))
* **sidebar:** keep PR badges on the branch they belong to [44] ([#270](https://github.com/alacritree/alacritree/issues/270)) ([09fe709](https://github.com/alacritree/alacritree/commit/09fe7092589ae5b602fa83df91121bf7f0d0fc7d))
* **worktree:** honor [workspace] for every create ([#245](https://github.com/alacritree/alacritree/issues/245)) ([d8c4317](https://github.com/alacritree/alacritree/commit/d8c4317501ea57550b757ce0dcd5c98b4583b624)), closes [#107](https://github.com/alacritree/alacritree/issues/107)
* **worktree:** stop a refused delete losing work ([#267](https://github.com/alacritree/alacritree/issues/267)) ([9fd3842](https://github.com/alacritree/alacritree/commit/9fd3842e60f87438d67a3fab0e23c5aae722484b))
* **zellij:** poll WSL through the resident helper ([#280](https://github.com/alacritree/alacritree/issues/280)) ([8efb72a](https://github.com/alacritree/alacritree/commit/8efb72a1aedb781c86c9f1aad4d64ef28f5dacdb))


### Performance Improvements

* **herdr:** follow herdr through its event stream [48] ([#275](https://github.com/alacritree/alacritree/issues/275)) ([b51ae38](https://github.com/alacritree/alacritree/commit/b51ae38d39a7d197324458d9bc663c3587723f9a))
* **wsl:** cache an empty distro list once settled ([#266](https://github.com/alacritree/alacritree/issues/266)) ([0fb2151](https://github.com/alacritree/alacritree/commit/0fb2151cf004049781b0de5f041ceef4f7e392d6))

## [0.12.0](https://github.com/alacritree/alacritree/compare/v0.11.0...v0.12.0) (2026-09-12)


### Features

* **config,cli:** point alacritree at its config, logs and state [12] ([#214](https://github.com/alacritree/alacritree/issues/214)) ([a2ffe1e](https://github.com/alacritree/alacritree/commit/a2ffe1efbe61f6b2a75ca90d1be3f97e6fd2dfe8))
* **palette,sidebar:** reach a herdr agent by typing its name [15] ([#217](https://github.com/alacritree/alacritree/issues/217)) ([1cbe828](https://github.com/alacritree/alacritree/commit/1cbe82862a067496ab5e05280144cdcc534749d2))
* **render:** GPU grid with decorations from font metrics [2] ([#203](https://github.com/alacritree/alacritree/issues/203)) ([d211b6c](https://github.com/alacritree/alacritree/commit/d211b6ce270c05df97a2114cdf4aef199a519030))
* **schema:** publish a default value for every config key [14] ([#216](https://github.com/alacritree/alacritree/issues/216)) ([690daff](https://github.com/alacritree/alacritree/commit/690daff8db6ef726804a52c8c4dd5bd71f75156e))
* **schema:** suggest binding action names in editors [3] ([#205](https://github.com/alacritree/alacritree/issues/205)) ([1ce6dc3](https://github.com/alacritree/alacritree/commit/1ce6dc3684cb6b2cc9d40d18b578b3789ba0154a))
* **sidebar:** land closes on the ring and follow the active row [10] ([#212](https://github.com/alacritree/alacritree/issues/212)) ([85a0b44](https://github.com/alacritree/alacritree/commit/85a0b44345673c4bea63e0167368c67724c1e005))
* **sidebar:** list and attach herdr agents [13] ([#215](https://github.com/alacritree/alacritree/issues/215)) ([b0f5bfb](https://github.com/alacritree/alacritree/commit/b0f5bfb7cae3ffdc0b48e19e36ceac43d16d8132))
* **sidebar:** reorder sessions by drag or by key [9] ([#211](https://github.com/alacritree/alacritree/issues/211)) ([8d05d70](https://github.com/alacritree/alacritree/commit/8d05d705793a816862eef3f6a502ae3227b8c279))


### Bug Fixes

* **select:** keep the edge columns when dragging off the grid [4] ([#206](https://github.com/alacritree/alacritree/issues/206)) ([efce9f3](https://github.com/alacritree/alacritree/commit/efce9f3938a1a06b7e731a73921299bb5a5bf5d5))
* **sidebar:** use Codex Braille spinner ([#218](https://github.com/alacritree/alacritree/issues/218)) ([6dfd275](https://github.com/alacritree/alacritree/commit/6dfd275d86353ae10fbfa6f448d3f660ea24aa23))
* **wsl:** tear down a helper that stopped answering [8] ([#210](https://github.com/alacritree/alacritree/issues/210)) ([5045089](https://github.com/alacritree/alacritree/commit/50450891a3a238daed045acdc5667b75d787b7a7))


### Performance Improvements

* **fonts:** scan face coverage in parallel without sorting [11] ([#213](https://github.com/alacritree/alacritree/issues/213)) ([da88744](https://github.com/alacritree/alacritree/commit/da887447c5f861d3490ee8791f9b4e31cfe463e1))
* **session:** open the shell off the UI thread [7] ([#209](https://github.com/alacritree/alacritree/issues/209)) ([6b66d25](https://github.com/alacritree/alacritree/commit/6b66d2553c59815a6195f4dfee9f4fd1da10994e))
* **session:** stop background load starving the focused shell [1] ([#202](https://github.com/alacritree/alacritree/issues/202)) ([247767c](https://github.com/alacritree/alacritree/commit/247767ca9bcbd85d03e027e40e6ccacc8757bc20))
* **ui:** move blocking work onto a job pool [5] ([#207](https://github.com/alacritree/alacritree/issues/207)) ([60a0808](https://github.com/alacritree/alacritree/commit/60a0808fcfd78490b8c42135958c5cc346c91c26))

## [0.11.0](https://github.com/alacritree/alacritree/compare/v0.10.0...v0.11.0) (2026-08-31)


### Features

* **sidebar:** unify session status glyphs ([#199](https://github.com/alacritree/alacritree/issues/199)) ([3952cd5](https://github.com/alacritree/alacritree/commit/3952cd556943e86de7b64832c48b515ce04db0dd))


### Bug Fixes

* **pty:** hold a read-loop visit to one announcement [1] ([#195](https://github.com/alacritree/alacritree/issues/195)) ([4ca0744](https://github.com/alacritree/alacritree/commit/4ca0744cbc2a4376bb17360d30a024db82559928))

## [0.10.0](https://github.com/alacritree/alacritree/compare/v0.9.0...v0.10.0) (2026-08-24)


### Features

* **config:** publish a JSON Schema for taplo ([cadd663](https://github.com/alacritree/alacritree/commit/cadd6632e2794ed4b809a2afef3c8aff0f44875c))
* **config:** publish a JSON Schema for taplo [0] ([929b773](https://github.com/alacritree/alacritree/commit/929b7734019fb652bcc3ed3c155095a9fe26257e))
* **crash-log:** name the windows session end that closed us ([77535a2](https://github.com/alacritree/alacritree/commit/77535a2a4831c18d34aaaee13dc58c9e20703b92))
* **crash-log:** record why the process is exiting ([1e0a572](https://github.com/alacritree/alacritree/commit/1e0a572ef39352b628b0d3145f3899ba6383207b))
* **crash-log:** record why the process is exiting [4] ([b559b72](https://github.com/alacritree/alacritree/commit/b559b725a315fa4a31cc531259f32637a4c9f53d))
* **doctor:** report what each WSL distro can do ([db3bd8f](https://github.com/alacritree/alacritree/commit/db3bd8f770a038e3f864261bb1fa1b3de84397db))
* **doctor:** report what each WSL distro can do [1] ([00b6890](https://github.com/alacritree/alacritree/commit/00b6890d1d628a73e998a100f85b6e125b46c973))
* **font:** grow over-wide glyphs into blanks ([9eca4a7](https://github.com/alacritree/alacritree/commit/9eca4a708f464924839c3aa9910c3cd94659264a))
* **font:** grow over-wide icons into trailing blanks [5] ([6320bf9](https://github.com/alacritree/alacritree/commit/6320bf9a2c48ea6da793edd253461a2ed602317c))
* **input:** report associated text in kitty sequences ([9260fca](https://github.com/alacritree/alacritree/commit/9260fca76f6e2e36ab3bbd2a59aca93f9765d1d2))
* **palette:** list shell profiles as command palette rows ([fc0de1b](https://github.com/alacritree/alacritree/commit/fc0de1baaab2a973c7831225cb1fa696eb062813))
* **profiles:** open shell profiles from the palette and sidebar [3] ([4b10b96](https://github.com/alacritree/alacritree/commit/4b10b96ade56f17a3edac30bbb00acbb8bf31a45))
* **sidebar:** add shell profiles to worktree row context menu ([30f0afc](https://github.com/alacritree/alacritree/commit/30f0afcecfc0c9fecbffc56b090eeb3f88b0c3c0))
* **sidebar:** grey a worktree whose checkout went away ([2bc7459](https://github.com/alacritree/alacritree/commit/2bc745968a3087df49ed7139bd42dfdee8c13e79))


### Bug Fixes

* **app:** make a failed spawn dismissible ([ff442ee](https://github.com/alacritree/alacritree/commit/ff442ee0640b8f0f7c66e59d9b1b0173c0a1b7f5))
* **color_glyph:** borrow mapped font bytes ([6ac1b79](https://github.com/alacritree/alacritree/commit/6ac1b7931b67fb2fdc0409890ae5dfbbec02b57f))
* **color_glyph:** memoize the chain lookup ([3f75d54](https://github.com/alacritree/alacritree/commit/3f75d5487df8fa6d29e6ffe2a1ed350579157633))
* **font:** let a blank join the run beside it ([df65943](https://github.com/alacritree/alacritree/commit/df65943900443d62fcd21a5be72d05cd7a2dafd0))
* **fonts:** keep bundled fallbacks in UI variants ([35b2803](https://github.com/alacritree/alacritree/commit/35b28038e8cf1037c7a33bc09e6f8d3e0140d939))
* **fonts:** rank egui's bundled faces last ([36c7c28](https://github.com/alacritree/alacritree/commit/36c7c288688dcabcbfb27aeb41acc11e340cd2aa))
* **fonts:** rank egui's bundled faces last [3] ([5024bc4](https://github.com/alacritree/alacritree/commit/5024bc44109eb9edcb10e1a16d4c0a52a68f8224))
* **input:** report the shifted key in kitty sequences ([477cf8c](https://github.com/alacritree/alacritree/commit/477cf8ca615bd6eed7e22c7e38b49c0302a8064b))
* **input:** report the shifted key in kitty sequences [5] ([7fccad3](https://github.com/alacritree/alacritree/commit/7fccad337f1ea34e4ea687dade7dfc2da373dcaa))
* **powerline:** fit separators to any cell aspect ([dbfed16](https://github.com/alacritree/alacritree/commit/dbfed166a9965707e13056dd824db49309f493b2))
* **powerline:** fit separators to any cell aspect [4] ([1c271b9](https://github.com/alacritree/alacritree/commit/1c271b960a4f3c06b516a54eb38df4c0ea511a48))
* **profiles:** dedupe command string and fix sidebar spawn recovery ([de3ef36](https://github.com/alacritree/alacritree/commit/de3ef36dd11b7e3768dd030caf9e870ad4815932))
* **pty:** stop large writes freezing the grid on Windows [6] ([5c0601b](https://github.com/alacritree/alacritree/commit/5c0601bc5d2bd40250b6e28a0dc9e495fa9d090c))
* **render:** paint backgrounds before glyphs ([12f4e3b](https://github.com/alacritree/alacritree/commit/12f4e3bbabbc50c9aaa9ab054a36b5093c23129a))
* **render:** paint backgrounds before glyphs [2] ([247a38b](https://github.com/alacritree/alacritree/commit/247a38bc77dd8adb6802faf2ee82538c0ee586ac))
* **sidebar:** judge a worktree by its .git, not its directory ([f1e32d2](https://github.com/alacritree/alacritree/commit/f1e32d2a9512f037b37b85af166741643b8b9705))
* **sidebar:** keep a dead worktree reachable while it holds shells ([302f063](https://github.com/alacritree/alacritree/commit/302f0639f86d81233683ced98c39d98602025236))
* **sidebar:** paint the liveness answer that just arrived ([3e5e07b](https://github.com/alacritree/alacritree/commit/3e5e07b4857e1d990a231a6a7edbdcf16af9bf9c))
* **sidebar:** scope profile menu width bound to actual profiles ([49fd3ba](https://github.com/alacritree/alacritree/commit/49fd3ba795205f4767e02d896270addbf0f77771))
* **sidebar:** skip vanished worktrees when cycling ([147cddf](https://github.com/alacritree/alacritree/commit/147cddf2b91abbc70ac7f622e873d8b13221363c))
* **sidebar:** stop the liveness tick repainting every frame ([72e2f96](https://github.com/alacritree/alacritree/commit/72e2f96cb81d3f5577a241b224f4db83b81834d9))
* **sidebar:** tell the truth about a worktree whose checkout is gone [2] ([14b3a74](https://github.com/alacritree/alacritree/commit/14b3a74ec90ff1cd71140c16078ba6139bbe5101))
* **worktree:** ask one question about a vanished checkout ([875e234](https://github.com/alacritree/alacritree/commit/875e2347ece952236540d4d49ae59f95ef53d735))


### Performance Improvements

* **fonts:** share mapped font bytes across caches [1] ([4ac210a](https://github.com/alacritree/alacritree/commit/4ac210ac186428fdf08a0c80a3074d8a146258ca))
* **fonts:** stop re-reading the fallback seed ([059d411](https://github.com/alacritree/alacritree/commit/059d411551a13db0ea0f24bd1ffbea930eb58d5c))
* **pty:** drain the console pipe ahead of parse ([d420abf](https://github.com/alacritree/alacritree/commit/d420abfd8a838de7923ce685f97970b7210f8fc1))
* **view:** read terminal state once per frame ([3746381](https://github.com/alacritree/alacritree/commit/37463819899c845f9fd4692810afdf8872a5ae76))

## [0.9.0](https://github.com/alacritree/alacritree/compare/v0.8.1...v0.9.0) (2026-08-07)


### Features

* **cli:** add the crashes subcommand ([8eab42f](https://github.com/alacritree/alacritree/commit/8eab42f5dcfe9796eaefcb6c92722be20ce8ff37))
* **config:** add icon keys for the chrome action buttons ([6126dc1](https://github.com/alacritree/alacritree/commit/6126dc167537b38426d216bdf94a571073f5d112))
* **config:** add IconStyle parsing from a string or table ([9682285](https://github.com/alacritree/alacritree/commit/9682285f0b54b0363ba333b929189dcfe4fb86b0))
* **config:** add the [debug] section ([2cff9f7](https://github.com/alacritree/alacritree/commit/2cff9f7e033460b4720420a6d2768acb2bfc3114))
* **config:** add ui.font variant family overrides ([25ed550](https://github.com/alacritree/alacritree/commit/25ed5502ea08eb626a32fbf475827694441c14dc))
* **config:** add ui.font.builtin_symbols ([cdd62ec](https://github.com/alacritree/alacritree/commit/cdd62ecfe39a3bb0ef6f611426b135f42021f62d))
* **config:** let ui.sidebar_attention override the attention color ([c35674e](https://github.com/alacritree/alacritree/commit/c35674e34c9b2f2221a721a4ab8f6f94a20ef086))
* **doctor:** report recorded crashes ([d3f2d6c](https://github.com/alacritree/alacritree/commit/d3f2d6cd2c47b0a02f00be5a1e2b127d9057fd77))
* **fonts:** embed a symbol subset for built-in glyphs ([685d3b4](https://github.com/alacritree/alacritree/commit/685d3b4c7234c3d3b7310b77dc6b3876eb21dfcf))
* **fonts:** register bold and italic families for the ui chain ([dab9177](https://github.com/alacritree/alacritree/commit/dab91773c275a36379996be66f59b3d510e06253))
* **fonts:** register the symbol face as a last resort ([b8aacd9](https://github.com/alacritree/alacritree/commit/b8aacd90419135af33d2ff7ea637cf145c0dc48f))
* **logging:** add log directory and process identity ([941b2d2](https://github.com/alacritree/alacritree/commit/941b2d219e1102c4d0b2ab76bcbfa6af177adc23))
* **logging:** arm crash recording on the GUI path ([789fef9](https://github.com/alacritree/alacritree/commit/789fef9af36c0310caa05d97e2d2d99ef2b59c52))
* **logging:** bound panic records per process ([94994d8](https://github.com/alacritree/alacritree/commit/94994d8d0a7c0d2f6989d9cebce7cda320974c9b))
* **logging:** prune artifacts by age and liveness ([70bbf9c](https://github.com/alacritree/alacritree/commit/70bbf9c8355fd111ce35a010121cc84be14a409d))
* **logging:** record panics to a per-process artifact ([d7d72e5](https://github.com/alacritree/alacritree/commit/d7d72e5504878b3ea9453a434277eaa37a1e2718))
* **logging:** tee the log stream to a per-process file ([672ae76](https://github.com/alacritree/alacritree/commit/672ae768e6f81925d1d014eb66ea483440e70f7d))
* **paste:** paste a path when the clipboard has no text [3] ([#163](https://github.com/alacritree/alacritree/issues/163)) ([6d315f9](https://github.com/alacritree/alacritree/commit/6d315f90ac9c93bf18773db9838adc1214098342))
* **session:** land a close on the neighbour ([#160](https://github.com/alacritree/alacritree/issues/160)) ([afff20c](https://github.com/alacritree/alacritree/commit/afff20c90a795412510f6a2a71c5f70ef8f99988))
* **sidebar:** add filter actions, PR filters, and search scope [5] ([#164](https://github.com/alacritree/alacritree/issues/164)) ([30a1335](https://github.com/alacritree/alacritree/commit/30a13357630217e8fee7839ab83aafd6e3aebe98))
* **sidebar:** gate icon hints behind icon_tooltips ([a1b5351](https://github.com/alacritree/alacritree/commit/a1b5351cae0f3e203b612f8afad862a0faa98046))
* **sidebar:** name what a status icon reports on hover ([64b4204](https://github.com/alacritree/alacritree/commit/64b4204a0fcdd527306c1b5bd80b61bffc8a8443))
* **sidebar:** paint a branch upstream badge on worktree rows ([29b9ee4](https://github.com/alacritree/alacritree/commit/29b9ee45fd935a551b8c111125398f75c4f971ca))
* **sidebar:** paint action buttons from config ([a1811ce](https://github.com/alacritree/alacritree/commit/a1811ce47a1dddda73670092fb03d9a8654aad78))
* **sidebar:** spell full row names out on hover [6] ([#165](https://github.com/alacritree/alacritree/issues/165)) ([ac42518](https://github.com/alacritree/alacritree/commit/ac4251890ac3c021f9a659ea9e6281144e854aaf))
* **sidebar:** style icons with color, weight, slant, and size ([44b9784](https://github.com/alacritree/alacritree/commit/44b978447ad126f259a436ae7a4041fffd080d74))
* **upstream:** add the upstream state type and worktree fields ([902e5a9](https://github.com/alacritree/alacritree/commit/902e5a9a7296669f86529493a8a1e487f57e8085))
* **upstream:** gate upstream discovery behind ui.upstream_status ([ec9273d](https://github.com/alacritree/alacritree/commit/ec9273d22147dab7d31159362a6a88b13a51686c))
* **upstream:** parse for-each-ref upstream tracking output ([b8f2d26](https://github.com/alacritree/alacritree/commit/b8f2d266ba1bc1f7de6c9c80cfd47311d41c667d))
* **upstream:** populate upstream state during project discovery ([f829d39](https://github.com/alacritree/alacritree/commit/f829d39fb11c3c6281cbd58621325f6f8de92c2d))
* **upstream:** read upstream state from a git2 branch walk ([74ea387](https://github.com/alacritree/alacritree/commit/74ea3875facb8a83cc7b57fdcc6dc36d02126c78))


### Bug Fixes

* **crash:** secure diagnostic artifacts ([14f3a37](https://github.com/alacritree/alacritree/commit/14f3a3733d86464f526974ad2aef50d11b1773f7))
* **doctor:** pin crash counts and drop dead after_exit flag ([64c5759](https://github.com/alacritree/alacritree/commit/64c5759fd274a0bbe8e4f6dd95969075b5b74d03))
* **fonts:** bind chrome families when font resolution fails ([dc50fa3](https://github.com/alacritree/alacritree/commit/dc50fa35f9418cebe296eb91c87646969aa8a249))
* **icons:** gate test-only glyph aggregates and drop task pointer ([2edf131](https://github.com/alacritree/alacritree/commit/2edf131581060b962e19a2a42a5b21407b3f6e2b))
* **logging:** prune session logs even when persistent_logging is off ([09b0b4b](https://github.com/alacritree/alacritree/commit/09b0b4b8f648281bee68b2805efadc5fe1d703fe))
* **logging:** recover the crash artifact from real failure modes ([d6d142d](https://github.com/alacritree/alacritree/commit/d6d142da7d4e83b3c99f91bab512e101b663c9fb))
* **logging:** restore terminal colour under Target::Pipe ([7192673](https://github.com/alacritree/alacritree/commit/7192673d7ec25fb576763f2276ec0046db395cf3))
* **palette:** fit and wrap on a narrow window ([552d912](https://github.com/alacritree/alacritree/commit/552d912630c899dabe3f49b691cf21243daa7d75))
* **sidebar:** surface icon hints inside a row ([bd0dcbd](https://github.com/alacritree/alacritree/commit/bd0dcbd306522dd2588421327c10b668ea48228d))
* **upstream:** drop badges for unreadable git state ([862c3d3](https://github.com/alacritree/alacritree/commit/862c3d356725a6b1cdd2ebde5838cdca657cd131))
* **upstream:** key wsl branches by plain ref name ([304c7fa](https://github.com/alacritree/alacritree/commit/304c7fa5ebdae8f8fe78683cf03903468b7117d9))

## [0.8.1](https://github.com/alacritree/alacritree/compare/v0.8.0...v0.8.1) (2026-08-03)


### Bug Fixes

* **mcp:** find socket without XDG_RUNTIME_DIR ([#169](https://github.com/alacritree/alacritree/issues/169)) ([1abb0f6](https://github.com/alacritree/alacritree/commit/1abb0f65cb5c6604cead163e2c8fd1c7e1063259))

## [0.8.0](https://github.com/alacritree/alacritree/compare/v0.7.1...v0.8.0) (2026-07-28)


### Features

* **palette:** add nav keys, sections, and columns ([#144](https://github.com/alacritree/alacritree/issues/144)) ([613393a](https://github.com/alacritree/alacritree/commit/613393a76194faf4c866987afd9938f2fc0e9d09))
* **sidebar:** add configurable path abbreviation styles [5] ([#152](https://github.com/alacritree/alacritree/issues/152)) ([497911b](https://github.com/alacritree/alacritree/commit/497911b7cce544234710412785cb265c9248db9d))
* **sidebar:** add search confirm/cancel actions [3] ([#138](https://github.com/alacritree/alacritree/issues/138)) ([d67c202](https://github.com/alacritree/alacritree/commit/d67c20255f32adb8f2b43e5b04a4540f20ab3d38))
* **sidebar:** keep the cursor when a row disappears [6] ([#153](https://github.com/alacritree/alacritree/issues/153)) ([ac6d3a5](https://github.com/alacritree/alacritree/commit/ac6d3a559c69a52feda9e7b9f21987b6f19976c2))
* **wsl:** advertise the binary path and hold the probe cache [1] ([#151](https://github.com/alacritree/alacritree/issues/151)) ([f637257](https://github.com/alacritree/alacritree/commit/f6372573426a45b524b572284261562ee74f8278))


### Bug Fixes

* **projects:** keep worktrees when unreachable ([#145](https://github.com/alacritree/alacritree/issues/145)) ([361ee88](https://github.com/alacritree/alacritree/commit/361ee8803108ca60a916e6225626e8b5f958b6f2))


### Performance Improvements

* **terminal:** cut input latency and output stalls [7] ([#154](https://github.com/alacritree/alacritree/issues/154)) ([2ea4408](https://github.com/alacritree/alacritree/commit/2ea44082fe0894ca9847117fef3673538cc071d1))

## [0.7.1](https://github.com/alacritree/alacritree/compare/v0.7.0...v0.7.1) (2026-07-23)


### Bug Fixes

* **macos:** use public process-group API ([#146](https://github.com/alacritree/alacritree/issues/146)) ([ddbd07e](https://github.com/alacritree/alacritree/commit/ddbd07e0d49c934fb1b343dfe009f3e5c04df017))

## [0.7.0](https://github.com/alacritree/alacritree/compare/v0.6.0...v0.7.0) (2026-07-23)


### Features

* **scratchpad:** add per-workspace notes ([#140](https://github.com/alacritree/alacritree/issues/140)) ([402b6c5](https://github.com/alacritree/alacritree/commit/402b6c5c8f2378d2fe7944e9b638aeacc8ac5ad6))


### Bug Fixes

* make missing worktree error dismissible ([#142](https://github.com/alacritree/alacritree/issues/142)) ([c1ad81c](https://github.com/alacritree/alacritree/commit/c1ad81c588969a5b4afd2cb02c1869d084bede76))
* **probe:** detect a nav-TUI anywhere in the foreground group ([#139](https://github.com/alacritree/alacritree/issues/139)) ([049b230](https://github.com/alacritree/alacritree/commit/049b23063935f901a1804c2659326ae0cd4b0dfa))

## [0.6.0](https://github.com/alacritree/alacritree/compare/v0.5.1...v0.6.0) (2026-07-21)


### Features

* add cross-workspace session cycling actions ([#124](https://github.com/alacritree/alacritree/issues/124)) ([403a1fe](https://github.com/alacritree/alacritree/commit/403a1fed48e8c82c1d580753e0d65cac30f042e2))
* add projects-sidebar keyboard actions ([#131](https://github.com/alacritree/alacritree/issues/131)) ([8e87b31](https://github.com/alacritree/alacritree/commit/8e87b319730af775ec6e2bd6c58b45aae29d7a47))
* **ipc:** share session id across the WSL boundary ([#132](https://github.com/alacritree/alacritree/issues/132)) ([0ab6d7e](https://github.com/alacritree/alacritree/commit/0ab6d7ecbb092fd38726032300d3604001341ebf))
* replace shortcuts window with a Ctrl+K command palette ([#133](https://github.com/alacritree/alacritree/issues/133)) ([e7ec0d2](https://github.com/alacritree/alacritree/commit/e7ec0d2e5d4b461783196b238c177c76840f52c9))
* **tabs:** hide session tab strip when only one session is open ([#130](https://github.com/alacritree/alacritree/issues/130)) ([32d0c07](https://github.com/alacritree/alacritree/commit/32d0c07deac27a7025ded032d88b14995732ea9b))


### Bug Fixes

* don't grab the parent console when stdout is already wired up ([#134](https://github.com/alacritree/alacritree/issues/134)) ([ec934d9](https://github.com/alacritree/alacritree/commit/ec934d93ea3a6f8c54b48beef3df6847f16d7421))

## [0.5.1](https://github.com/alacritree/alacritree/compare/v0.5.0...v0.5.1) (2026-07-20)


### Bug Fixes

* **macos:** dlopen libfontconfig to unblock the release build ([#125](https://github.com/alacritree/alacritree/issues/125)) ([1ff0fa3](https://github.com/alacritree/alacritree/commit/1ff0fa31b628d2e0a23a218422007b5444051c73))

## [0.5.0](https://github.com/alacritree/alacritree/compare/v0.4.1...v0.5.0) (2026-07-20)


### Features

* **config:** honor general.working_directory ([#113](https://github.com/alacritree/alacritree/issues/113)) ([93488be](https://github.com/alacritree/alacritree/commit/93488be3f6a10954b1231f6e3110f68ea60f4ec0))
* **ui:** debounce session attention pings ([#116](https://github.com/alacritree/alacritree/issues/116)) ([b7c2ffc](https://github.com/alacritree/alacritree/commit/b7c2ffcd6df638356c5c3842d5105cac5753dcbc))
* **ui:** focus sidebars on click ([#122](https://github.com/alacritree/alacritree/issues/122)) ([8412aa3](https://github.com/alacritree/alacritree/commit/8412aa3e3bf8f26683c5546da692f5375df73511))
* **wsl:** resident per-distro helper for probes and batched git [7] ([#110](https://github.com/alacritree/alacritree/issues/110)) ([652dc23](https://github.com/alacritree/alacritree/commit/652dc2340856014814c19e0bf7a4e4e01cb7e9d2))


### Bug Fixes

* **terminal:** drop pointer events under overlays ([#123](https://github.com/alacritree/alacritree/issues/123)) ([73d44d7](https://github.com/alacritree/alacritree/commit/73d44d77f930115caf85c8f22257b2516bf57438))
