#!/bin/bash
# Download the agent programs that tests/ci-agents.txt runs to target/agents (Linux x64).
# npm checks its packages against the lock file. No package script runs.
set -euo pipefail
cd "$(dirname "$0")/../.."
opencode=2.6.7
sum=528ca8f31e1260ac12e3a1898227637fec5254fd0286f0b56dbe740b8ba87217
trap 'echo "::error title=Download of agent programs failed::npm or GitHub did not deliver a pinned program. No GladTerm test ran in this job."' ERR

dir=$PWD/target/agents
rm -rf "$dir"
mkdir -p "$dir"
cp tests/agents/package*.json "$dir"
npm ci --prefix "$dir" --ignore-scripts --no-audit --no-fund
curl -fsSL --retry 5 --retry-all-errors -o "$dir/opencode.tar.gz" \
    "https://github.com/anomalyco/opencode/releases/download/v$opencode/opencode-linux-x64.tar.gz"
sha256sum --check <<< "$sum  $dir/opencode.tar.gz"
tar -xzf "$dir/opencode.tar.gz" -C "$dir" opencode
rm "$dir/opencode.tar.gz"
ln -s node_modules/@anthropic-ai/claude-code-linux-x64/claude "$dir/claude"
ln -s node_modules/@openai/codex-linux-x64/vendor/x86_64-unknown-linux-musl/bin/codex "$dir/codex"
ln -s node_modules/.bin/{claude-agent-acp,codex-acp} "$dir"
for program in claude codex opencode; do
    HOME=$dir "$dir/$program" --version
done
