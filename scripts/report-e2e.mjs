/**
 * Turn a Playwright JSON report into GitHub check annotations.
 *
 * The browser specs run in CI against the built bundle and, after deployment,
 * against the live site. This reporter makes failures readable through the
 * checks API (and the job summary) without needing the raw job log.
 */
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

const reportPath = process.argv[2] ?? 'playwright-report/results.json';

function escape(value) {
  return String(value).replace(/%/g, '%25').replace(/\r/g, '%0D').replace(/\n/g, '%0A');
}

function fail(title, message) {
  console.log(`::error title=${escape(title)}::${escape(message).slice(0, 6000)}`);
}

function collect(suites, out = []) {
  for (const suite of suites ?? []) {
    for (const spec of suite.specs ?? []) {
      for (const test of spec.tests ?? []) {
        out.push({
          title: `${spec.title}`,
          ok: test.status === 'expected',
          results: test.results ?? [],
        });
      }
    }
    collect(suite.suites, out);
  }
  return out;
}

if (!existsSync(reportPath)) {
  console.log(`::warning title=Playwright::No JSON report at ${reportPath}`);
} else {
  const report = JSON.parse(readFileSync(reportPath, 'utf8'));
  const tests = collect(report.suites);
  const failed = tests.filter((test) => !test.ok);
  console.log(`Playwright: ${tests.length - failed.length}/${tests.length} passed`);
  for (const test of failed) {
    const detail = test.results
      .flatMap((result) => [result.error?.message ?? '', result.error?.stack ?? ''])
      .join('\n')
      .split('\n')
      .slice(0, 25)
      .join('\n');
    fail(`e2e failed: ${test.title}`, detail);
  }
}

// Attach the first error context of each failed test, which Playwright writes
// even when the trace viewer is not used.
for (const directory of ['test-results']) {
  if (!existsSync(directory)) continue;
  for (const entry of readdirSync(directory)) {
    const path = join(directory, entry, 'error-context.md');
    if (existsSync(path) && statSync(path).size > 0) {
      console.log(
        `::warning title=${escape(entry)}::${escape(readFileSync(path, 'utf8')).slice(0, 4000)}`,
      );
    }
  }
}
