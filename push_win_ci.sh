#!/usr/bin/env bash
set -u
repo=elmohamdy20408-hue/studio-win-build
for f in .github/five_steps_run.py .github/workflows/five-steps.yml; do
  content=$(base64 -w0 "$f")
  sha=$(gh api "repos/$repo/contents/$f?ref=win-ci" --jq .sha 2>/dev/null)
  if [ -n "$sha" ]; then
    gh api -X PUT "repos/$repo/contents/$f" -f message="five-steps: the driver and the workflow" -f content="$content" -f sha="$sha" -f branch=win-ci --jq '.commit.sha[0:7]' 2>&1 | tail -1
  else
    gh api -X PUT "repos/$repo/contents/$f" -f message="five-steps: the driver and the workflow" -f content="$content" -f branch=win-ci --jq '.commit.sha[0:7]' 2>&1 | tail -1
  fi
done
gh api "repos/$repo/contents/.github/five_steps_run.py?ref=win-ci" --jq '.name + " " + (.size|tostring)'
gh api "repos/$repo/contents/.github/workflows/five-steps.yml?ref=win-ci" --jq '.name + " " + (.size|tostring)'
