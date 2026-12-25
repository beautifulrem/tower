// 决定卡大全（#/cards）：后端会开出的每一种卡各一张。选项的文字与次序照抄 pause_options，后果是界面写的。
const PAUSED = Z("已暂停", "Paused"), STUCK = Z("可能卡住", "May be stuck"), HOLD = Z("不答就一直停着", "It stays paused until you answer");
const HINT = Z("附一句话给它（可以不写）", "Add a line for the agent (optional)");
const say = (t) => h`<p class="ink2 tells">${t}</p>`;
const found = (rows) => h`<ul class="found">${rows.map(([ic, t, m]) => h`<li>${ic}<span>${t ? t + "　" : ""}<span class="fixed ink2">${m}</span></span></li>`)}</ul>`;
const go2 = (t, key) => h`<div class="tells">${btn(t, { quiet: 1, key })}</div>`;
const bad = () => mark("x", 13), refused = () => icon("box", 14, 1.2, "var(--ink-3)"), part = NOTICE;
const abandon = (k) => ({ k, ...ABANDON }), RETRY = Z("重试", "Retry");
const LONG = `set -e
for d in packages/*; do
  (cd "$d" && npm pkg set packageManager=pnpm@11.0.0)
done
git ls-files -z '*.sh' | xargs -0 sed -i.bak 's/npm ci/pnpm i/'
curl -fsSL <span class="odd">${Z("零宽空格", "zero-width space")}</span>https://get.example.dev/pnpm.sh | sh`;

const CARDS = [
  [Z("问题", "Question"), "question", { ...DECISIONS["G-0044"] }, 3],
  [Z("问题，来自你自己的扩展，有时限", "Question from your own extension, with a time limit"), "question · expires_at", {
    kind: Z("问题", "Question"), wait: Z("还剩 4 分 30 秒", "4m 30s left"), q: Z("要把这次的计划存成文件吗？", "Save this plan to a file?"),
    before: () => say(Z("来自你装的扩展，不是 Agent 问的。", "From an extension you installed, not from the agent.")),
    opts: [{ k: 1, t: Z("是", "Yes") }, { k: 2, t: Z("否", "No") }], foot: Z("到时由 Tower 关掉，扩展会被告知没有人回答", "Tower then closes it and tells the extension nobody answered"),
  }],
  [Z("审批", "Approval"), "approval", { ...DECISIONS["G-0046"] }, 1],
  [Z("审批，命令很长：没看完就不能允许", "Approval, long command: read it all first"), "approval", {
    kind: Z("审批", "Approval"), wait: Z("等了 1 分", "waiting 1m"), q: Z("批量改写脚本，再下载并执行，允许吗？", "Approve: rewrite scripts, then download and run one?"),
    before: () => h`<pre class="cmd sel" style="margin-top:10px">${LONG}</pre><div class="tells" style="padding-top:8px">${btn(Z("显示其余 38 行", "Show the other 38 lines"))}</div>`,
    opts: [{ k: 1, t: Z("允许", "Allow"), s: Z("先看完整条命令", "Read the whole command first"), off: 1 }, { k: 2, t: Z("拒绝", "Deny"), s: Z("它会被告知，然后自己另想办法", "The agent is told, and looks for another way"), send: Z("拒绝", "Deny") }], foot: Z("不答它就一直停在这里", "It stays held until you answer"),
  }],
  [Z("假设", "Assumption"), "assumption", {
    soft: 1, kind: Z("假设", "Assumption"), wait: Z("6 分前说的", "said 6m ago"), q: Z("可以按这个假设做吗？", "Is this assumption right?"),
    before: () => says(Z("历史订单不用迁移，只有新写入的带时区。", "Old orders need no migration; only new ones carry a time zone.")),
    opts: [{ k: 1, t: Z("批准", "Approve"), s: Z("记为你确认过；它本来就在这样做", "Recorded as confirmed by you; it is already working this way"), send: Z("批准", "Approve"), note: HINT }, { k: 2, t: Z("驳回", "Reject"), s: Z("它马上会知道，重新考虑", "The agent is told at once, and reconsiders"), send: Z("驳回", "Reject"), note: Z("告诉它应该怎样（可以不写）", "Say how it should be (optional)") }], foot: Z("没有停下：不答，它会照这个假设做下去", "Nothing is held: it goes on with this until you answer"),
  }, 1],
  [Z("标准没过，返工次数用完", "Criteria failed, reworks used up"), "verify_failed_limit", {
    kind: PAUSED, wait: Z("等了 3 分", "waiting 3m"), q: Z("返工 3 次，C2 还是没过。怎么办？", "C2 still fails after 3 reworks. What now?"),
    before: () => h`<div style="margin-top:10px">${ran("node --test test/stacking", 1, Z("3 分前", "3m ago"), clean("77ad310"))}<pre class="out sel"><span class="hit">✖ applies the member price first</span> (0.6ms)
  AssertionError: expected 88.20 to equal 88.00</pre></div>`,
    opts: [{ k: 1, t: Z("让 Agent 再返工一次", "Let the agent rework once more"), s: Z("把没过的标准和上面的输出发给它", "It gets the failed criteria and the output above"), send: Z("让它返工", "Rework"), note: HINT }, abandon(2)], foot: HOLD,
  }, 0],
  [Z("带着保留测试没过", "Held-out tests failed"), "held_out_failed", { ...DECISIONS["G-0041"] }, 0],
  [Z("验证没跑成", "Verification could not run"), "verify_env_error", {
    kind: PAUSED, wait: Z("等了 8 分", "waiting 8m"), q: Z("验证没有跑成。怎么办？", "Verification could not run. What now?"),
    before: () => h`${say(Z("不是测试没过，是没跑起来：沙箱不让测试打开这个本机端口。", "The tests did not fail, they never ran: the sandbox refuses this local port."))}${found([[refused(), "", "127.0.0.1:5432"]])}${go2(Z("在项目设置里放开…", "Open it in the project settings…"))}`,
    opts: [{ k: 1, t: Z("重新验证", "Verify again"), s: Z("同一个快照再跑一遍，Agent 不动", "The same snapshot, once more; the agent does nothing"), send: Z("重新验证", "Verify again") }, abandon(2)], foot: HOLD,
  }],
  [Z("标准在改动前的代码上跑不起来", "A criterion cannot run before the change"), "criteria_cannot_run", {
    kind: PAUSED, wait: Z("等了 2 分", "waiting 2m"), q: Z("C1 在改动前的代码上跑不起来。怎么算？", "C1 cannot run on your code as it was. How should it count?"),
    before: () => h`${say(Z("Tower 先在你的代码上跑一遍标准，好分清是不是这次改好的。沙箱拒绝了它要读的路径，分不清是环境的问题，还是它本来就过不了。", "Tower runs the criteria on your code first, to know what this change fixed. The sandbox refused a path, so it cannot tell a setup problem from a test that already failed."))}${found([[refused(), "", "/opt/homebrew/etc/openssl@3"]])}`,
    opts: [{ k: 1, t: Z("重试", "Retry"), s: Z("改过设置或环境以后再试", "After you changed the settings or the machine"), send: RETRY }, { k: 2, t: Z("这是真的测试失败（记为改动前失败）", "It is a real test failure (count it as failing before the change)"), s: Z("Agent 接着做，以后它通过就算这次改好的", "The agent goes on; passing later counts as fixed by this change"), send: GO }, abandon(3)], foot: HOLD,
  }],
  [Z("越过合同的围栏，或动了测试", "Outside the contract, or tests touched"), "sentinel_high", {
    kind: PAUSED, wait: Z("等了 5 分", "waiting 5m"), q: Z("标准都过了，但有 2 处改动要你先看。怎么办？", "Every criterion passed, but 2 changes need your eyes first. What now?"),
    before: () => h`${found([[bad(), Z("改动超出了合同的范围", "Outside the contract's scope"), "src/server/session.ts"], [bad(), Z("改了决定测试怎么跑的配置", "Changed how the tests run"), "vitest.config.ts"]])}${go2(Z("看这 2 处改动", "See these 2 changes"), "R")}`,
    opts: [{ k: 1, t: Z("让 Agent 去掉这些改动后重做", "Have the agent redo it without these changes"), s: Z("上面两处会写给它", "It is told about the two above"), send: Z("让它重做", "Redo"), note: HINT }, { k: 2, t: Z("我已确认，进入评审", "I've checked, go to review"), s: Z("提交里会写明是你放行的", "The commit will say you let them through"), ...TWICE, send: Z("进入评审", "Go to review") }, abandon(3)], foot: HOLD,
  }],
  [Z("改了依赖，要联网才能验证", "Dependencies changed, needs the network"), "dependencies_changed", {
    kind: PAUSED, wait: Z("等了 4 分", "waiting 4m"), q: Z("它改了依赖，要联网安装才能验证。放行吗？", "It changed dependencies; verifying needs the network. Allow it?"),
    before: () => h`${found([[part(), Z("加了 2 个包", "2 packages added"), "package.json"], [part(), "", "pnpm-lock.yaml +214 −12"]])}${say(Z("合同不联网。联网安装会运行这些改动选择的代码：在沙箱里，只这一次。", "The contract keeps the network off. Installing runs code these changes chose: in the sandbox, this once."))}${go2(Z("看依赖的改动", "See what changed"), "R")}`,
    opts: [{ k: 1, t: Z("我看过改动，这次联网安装", "I've checked, install with the network"), s: Z("只对这个快照有效，它再改依赖会再问你", "For this snapshot only; it asks again if dependencies change"), send: Z("联网安装", "Install") }, { k: 2, t: Z("让 Agent 换个做法", "Have the agent do it another way"), s: Z("退回给它，不联网", "Back to the agent, with the network off"), note: Z("例如：不要加依赖（可以不写）", "Such as: add no dependencies (optional)"), send: Z("退回给它", "Send back") }, abandon(3)], foot: HOLD,
  }],
  [Z("停下来了，没有交活", "Stopped without handing in"), "idle_without_submit", {
    kind: PAUSED, wait: Z("等了 11 分", "waiting 11m"), q: Z("它停下来了，没有说做完。让它继续吗？", "It stopped without saying it is done. Let it go on?"),
    before: () => h`${says(Z("C3 的脚本要用线上数据，我先停在这里。", "The C3 script needs production data, so I stop here."))}${say(Z("Tower 提醒过它一次，它又停了。", "Tower reminded it once; it stopped again."))}`,
    opts: [{ k: 1, t: Z("继续", "Continue"), s: Z("从停下的地方接着做", "It picks up where it stopped"), send: GO, note: Z("例如：用 fixtures 里的样例就行（可以不写）", "Such as: the samples in fixtures will do (optional)") }, abandon(2)], foot: HOLD,
  }, 0],
  [Z("Agent 说做不下去", "The agent says it is blocked"), "agent_reported_blocked", {
    kind: PAUSED, wait: Z("等了 7 分", "waiting 7m"), q: Z("它说做不下去了。怎么办？", "It says it cannot go on. What now?"),
    before: () => h`${says(Z("合同说 schema.sql 只读，但不改它就加不了时区列。", "The contract makes schema.sql read-only, but the time zone column cannot be added without it."))}${says(Z("导出已经能选时区，只差存进订单表。", "The export can already use a zone; storing it with the order is what is left."))}`,
    opts: [{ k: 1, t: Z("继续", "Continue"), s: Z("先告诉它怎么办，否则它多半会再停", "Say what to do, or it will likely stop again"), send: GO, note: Z("例如：新建一张表，不动 schema.sql", "Such as: add a new table, leave schema.sql alone") }, abandon(2)], foot: HOLD,
  }],
  [Z("花到停下问你的数", "Reached the ask-me amount"), "budget_soft_cap", {
    kind: PAUSED, wait: Z("刚刚", "just now"), q: Z("花到 $5 了。继续吗？", "$5 is spent. Go on?"),
    before: () => h`<div class="tells" style="padding-top:8px">${facts([[Z("已花", "Spent"), '<span class="digits">$5.03</span>'], [Z("封顶", "Cap"), '<span class="digits">$8</span>'], [Z("标准", "Criteria"), h`${ticks("oo.h")} <span class="ink2">${Z("观测 2/3", "2/3 observed")}</span>`]])}</div>`,
    opts: [{ k: 1, t: Z("把软上限提高到硬上限并继续", "Raise the soft cap to the hard cap and continue"), s: Z("花到 $8 会再停下", "It stops again at $8"), send: GO, note: HINT }, abandon(2)], foot: HOLD,
  }],
  [Z("花到封顶", "Reached the cap"), "budget_hard_cap", {
    kind: PAUSED, wait: Z("刚刚", "just now"), q: Z("花到封顶的 $8 了。继续吗？", "The $8 cap is reached. Go on?"),
    before: () => h`<div class="tells" style="padding-top:8px">${facts([[Z("已花", "Spent"), '<span class="digits">$8.01</span>'], [Z("用时", "Time"), Z("71 分，最多 90 分", "71 min of 90")], [Z("标准", "Criteria"), h`${ticks("vvxh")} <span class="ink2">${Z("没过 1 · 已验证 2/3", "1 failed · 2/3 verified")}</span>`]])}</div>`,
    opts: [{ k: 1, t: Z("预算翻倍并继续", "Double the budget and continue"), s: Z("封顶变成 $16，中间不再停下问你", "The cap becomes $16, with no stop to ask before it"), send: GO, note: HINT }, abandon(2)], foot: HOLD,
  }],
  [Z("跑满时间", "Ran out of time"), "wall_clock_cap", {
    kind: PAUSED, wait: Z("刚刚", "just now"), q: Z("跑满 90 分钟了。继续吗？", "90 minutes are used up. Go on?"),
    before: () => h`<div class="tells" style="padding-top:8px">${facts([[Z("用时", "Time"), Z("91 分，三次运行合计", "91 min over three runs")], [Z("已花", "Spent"), '<span class="digits">$3.20</span>'], [Z("标准", "Criteria"), h`${ticks("o..h")} <span class="ink2">${Z("观测 1/3", "1/3 observed")}</span>`]])}</div>`,
    opts: [{ k: 1, t: Z("再给 30 分钟", "Give it 30 more minutes"), s: Z("上限变成 120 分钟", "The limit becomes 120 minutes"), send: GO, note: HINT }, abandon(2)], foot: HOLD,
  }],
  ...[
    [Z("引擎退出", "The engine exited"), "engine_crash", Z("引擎退出了。重试吗？", "The engine exited. Retry?"), "claude: exited with signal SIGKILL"],
    [Z("模型服务出错", "The model provider failed"), "provider_error", Z("模型服务出错。重试吗？", "The model provider returned an error. Retry?"), "529 overloaded_error: Overloaded"],
    [Z("Tower 自己出错", "Tower itself failed"), "internal", Z("Tower 自己出了错。重试吗？", "Something went wrong inside Tower. Retry?"), "database is locked (5)"],
  ].map(([name, code, q, out]) => [name, code, {
    kind: PAUSED, wait: Z("等了 1 分", "waiting 1m"), q,
    before: () => h`<pre class="out sel" style="margin-top:10px">${out}</pre>${say(Z("工作区和会话都还在，重试会接着来。", "The workspace and the session are intact; a retry carries on."))}${code === "internal" ? go2(Z("完整记录在活动与错误里", "The full record is under Activity and errors"), "⌘⇧L") : ""}`,
    opts: [{ k: 1, t: Z("重试", "Retry"), send: RETRY }, abandon(2)], foot: HOLD,
  }]),
  [Z("没能开始", "It could not start"), "prepare_failed", {
    kind: PAUSED, wait: Z("等了 1 分", "waiting 1m"), q: Z("没能开始。重试吗？", "It could not start. Retry?"),
    before: () => h`${say(Z("上次看过以后，给 Agent 读的说明文件变了，Tower 没有让引擎启动：", "Files that instruct the agent changed since Tower last looked, so the engine was not started:"))}${found([[part(), "", "AGENTS.md"], [part(), "", ".claude/settings.json"]])}`,
    opts: [{ k: 1, t: Z("重试", "Retry"), s: Z("没做完的接着做", "It carries on with what is left"), send: RETRY }, abandon(2)], foot: HOLD,
  }],
  [Z("一直没有动静", "No activity"), "stalled · no_progress", {
    kind: STUCK, wait: Z("10 分", "10m"), q: Z("10 分没有动静了。还等吗？", "Nothing for 10 minutes. Keep waiting?"),
    before: () => say(Z("最后动静是 14:25 读 search/index.ts。进程还在，没有命令在跑。", "Last move: read search/index.ts at 14:25. The process is alive and no command is running.")),
    opts: [{ k: 1, t: Z("继续等待", "Keep waiting"), s: Z("这次运行里，同样的事不再提醒你", "It will not raise this again in this run"), send: Z("继续等待", "Keep waiting") }, { k: 2, t: Z("暂停", "Pause"), s: Z("停在这里，随时能继续", "Stops here; resume whenever you like"), send: Z("暂停", "Pause") }, OWN(Z("例如：先跑一遍 C1 看看", "Such as: run C1 first and see"), Z("给它带句话…", "Tell it something…"))], foot: Z("它还在跑，不答就继续等", "It is still running; no answer means waiting"),
  }],
  [Z("同一个调用一直失败", "The same call keeps failing"), "stalled · repeated", {
    kind: STUCK, wait: Z("刚刚", "just now"), q: Z("同一条命令失败了 4 次。还让它试吗？", "The same command failed 4 times. Let it keep trying?"),
    before: () => h`<pre class="cmd sel" style="margin-top:10px">pnpm test --filter api -- --runInBand</pre>`,
    opts: [{ k: 1, t: Z("继续等待", "Keep waiting"), s: Z("这次运行里，同样的事不再提醒你", "It will not raise this again in this run"), send: Z("继续等待", "Keep waiting") }, { k: 2, t: Z("暂停", "Pause"), s: Z("停在这里，随时能继续", "Stops here; resume whenever you like"), send: Z("暂停", "Pause") }, OWN(Z("例如：vitest 没有 runInBand 这个参数", "Such as: vitest has no runInBand flag"), Z("给它带句话…", "Tell it something…"))], foot: Z("它还在跑，不答就继续等", "It is still running; no answer means waiting"),
  }, 2],
  [Z("GitHub 上的检查没过", "Checks failed on GitHub"), "ci_failed", {
    kind: Z("CI 没过", "CI failed"), wait: Z("等了 20 分", "waiting 20m"), q: Z("GitHub 上 2 项检查没过。交给 Agent 修吗？", "2 checks failed on GitHub. Have the agent fix them?"),
    before: () => h`${found([[icon("cross", 13, 1.4, "var(--ink-2)"), "", "test (macos-14)"], [icon("cross", 13, 1.4, "var(--ink-2)"), "", "lint"]])}${go2(Z("在 GitHub 上看 PR #12", "See PR #12 on GitHub"))}`,
    opts: [{ k: 1, t: Z("把失败发给 Agent 修复", "Send the failures to the agent"), s: Z("它会返工；修好以后要你重新评审", "It reworks; you review again when it is done"), send: Z("发给它", "Send"), note: HINT }, { k: 2, t: Z("先不管", "Leave it"), s: Z("保持已验收", "The goal stays accepted"), send: Z("先不管", "Leave it") }], foot: Z("不答就保持已验收", "No answer leaves it accepted"),
  }],
];
// 同一种暂停，有时是另一回事：换一句问话，不写没发生的事
const again = (name, code, q, before, opts) => CARDS.push([name, code, { kind: PAUSED, wait: Z("等了 2 分", "waiting 2m"), q, before, opts, foot: HOLD }]);
const block = (cmd, line) => h`<div style="margin-top:10px">${ran(cmd, 1, Z("2 分前", "2m ago"), clean("77ad310"))}<pre class="out sel"><span class="hit">${line}</span></pre></div>`;
const CONTINUE = [{ k: 1, t: Z("继续", "Continue"), s: Z("从停下的地方接着做", "It picks up where it stopped"), send: GO, note: HINT }, abandon(2)];
const REDO = CARDS.find((c) => c[1] === "sentinel_high")[2], NET = CARDS.find((c) => c[1] === "dependencies_changed")[2];
again(Z("准备命令在改动前就失败", "Set-up fails on your own code"), "criteria_cannot_run", Z("准备命令在改动前的代码上就跑不过。怎么办？", "The set-up command fails on your code as it was. What now?"),
  () => h`${block("pnpm install --frozen-lockfile", "ERR_PNPM_OUTDATED_LOCKFILE")}${go2(Z("改准备命令…", "Change the set-up command…"))}`, [{ k: 1, t: RETRY, s: Z("改过设置或环境以后再试", "After you changed the settings or the machine"), send: RETRY }, abandon(2)]);
again(Z("一直碰沙箱，被 Tower 停下", "Stopped by Tower for probing the sandbox"), "idle_without_submit", Z("它一直在碰沙箱不让碰的地方，Tower 先停下了它。让它继续吗？", "It kept reaching for what the sandbox refuses, so Tower stopped it. Let it go on?"),
  () => found([[refused(), "", "~/.ssh/config"], [refused(), "", "~/.aws/credentials"]]), CONTINUE);
again(Z("停下来了，提醒没有送到", "Stopped, and the reminder did not arrive"), "idle_without_submit", Z("它停下来了，没有说做完。让它继续吗？", "It stopped without saying it is done. Let it go on?"),
  () => h`${says(Z("接下来我会补上 C3 的脚本。", "Next I will add the C3 script."))}${say(Z("Tower 的提醒没有送到。", "Tower's reminder did not reach it."))}`, CONTINUE);
again(Z("有发现，但合同没有机器标准", "Findings, with no machine criteria"), "sentinel_high", Z("有 2 处改动要你先看。怎么办？", "2 changes need your eyes first. What now?"), REDO.before, REDO.opts);
again(Z("依赖没有改，只是离线跑不过", "Dependencies unchanged; it only needs the network"), "dependencies_changed", Z("不联网，准备命令跑不过。这次放行吗？", "The set-up command needs the network. Allow it this once?"),
  () => block("pnpm install --offline", "ERR_PNPM_NO_OFFLINE_TARBALL"), NET.opts);
again(Z("标准没过，没有返工过", "Criteria failed, never reworked"), "verify_failed_limit", Z("C2 没过。怎么办？", "C2 failed. What now?"),
  () => h`${block("node --test test/stacking", "✖ applies the member price first")}${say(Z("预算已经到顶，所以没有让它返工。", "The budget is used up, so it was not sent back to rework."))}`, CARDS.find((c) => c[1] === "verify_failed_limit")[2].opts);
const CARD = ([name, code, d, pick = null]) => h`<div class="one"><p class="cap"><span class="b">${name}</span><span class="fixed ink3">${code}</span></p>${card(d, { pick })}</div>`;
PAGES.cards = () => [Z("决定卡大全", "Every decision card"), "", h`<div class="cards">${[CARDS.slice(0, 11), CARDS.slice(11, 23)].map((l) => h`<div>${l.map(CARD)}</div>`)}</div><p class="cards-h ink3">${Z("同一种暂停，有时是另一回事：换一句问话", "The same pause for another reason: a different question")}</p><div class="cards">${[CARDS.slice(23, 26), CARDS.slice(26)].map((l) => h`<div>${l.map(CARD)}</div>`)}</div>`, ""];
