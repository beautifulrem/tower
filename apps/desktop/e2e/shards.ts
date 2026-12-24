import type { Reporter } from "@playwright/test/reporter";

/**
 * Deals the tests to the shards in turn (`--shard`). Playwright gives each shard a run of the list instead, and the
 * slow tests stand together in it (the width sweeps of flows.spec.ts): one shard took twice as long as the other.
 */
export default class DealtShards implements Reporter {
  preprocess({ config, suite, testRun }: Parameters<NonNullable<Reporter["preprocess"]>>[0]) {
    const shard = config.shard;
    if (!shard) return;
    testRun.skipSharding();
    // A project another one depends on runs in full in every shard: Playwright lets none of its tests be left out.
    const needed = new Set(suite.suites.flatMap((s) => s.project()?.dependencies ?? []));
    const dealt = suite.suites.filter((s) => !needed.has(s.project()?.name ?? "")).flatMap((s) => s.allTests());
    dealt.forEach((test, i) => {
      if (i % shard.total !== shard.current - 1) testRun.exclude(test);
    });
  }
}
