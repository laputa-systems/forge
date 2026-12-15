interface CheckRun {
  name: string;
  conclusion: string | null;
  app: { slug: string } | null;
}

interface Octokit {
  rest: {
    repos: {
      get(params: { owner: string; repo: string }): Promise<{ data: { default_branch: string } }>;
    };
    checks: {
      listForRef(params: { owner: string; repo: string; ref: string; per_page: number }): Promise<{
        data: { total_count: number; check_runs: CheckRun[] };
      }>;
    };
  };
}

interface Context {
  repo: { owner: string; repo: string };
}

const OWN_JOBS = /^(Require the default branch|Build \(|Publish)/;

function blocks(run: CheckRun): boolean {
  if (run.app?.slug !== "github-actions" || OWN_JOBS.test(run.name)) return false;
  if (run.conclusion === "success" || run.conclusion === "skipped") return false;
  // A macOS check cancelled before it got a hosted runner does not block the Linux
  // builds; publishing still needs all three archives, so no release goes out without it.
  return !(run.conclusion === "cancelled" && run.name.includes("apple-darwin"));
}

export async function requireGreenDefaultBranch({ github, context }: { github: Octokit; context: Context }): Promise<void> {
  const ref = process.env.REF ?? "";
  const sha = process.env.SHA ?? "";
  const { owner, repo } = context.repo;
  const { data: repository } = await github.rest.repos.get({ owner, repo });
  if (ref !== `refs/heads/${repository.default_branch}`) {
    throw new Error(`run this on ${repository.default_branch}`);
  }
  const { data } = await github.rest.checks.listForRef({ owner, repo, ref: sha, per_page: 100 });
  const blocking = data.check_runs.filter(blocks);
  if (data.total_count === 0 || blocking.length > 0) {
    const names = blocking.map((run) => `${run.name}: ${run.conclusion ?? "pending"}`).join(", ");
    throw new Error(`CI for ${sha} is not green${names ? ` (${names})` : ""}`);
  }
}
