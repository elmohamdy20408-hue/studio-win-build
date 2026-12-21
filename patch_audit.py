import base64
import json
import subprocess
import sys

REPO = 'elmohamdy20408-hue/studio-win-build'
PATH = '.github/workflows/effects-audit.yml'


def gh(*args):
    out = subprocess.run(['gh', *args], capture_output=True, text=True)
    if out.returncode != 0:
        sys.stderr.write(out.stderr)
        raise SystemExit(out.returncode)
    return out.stdout


meta = json.loads(gh('api', f'repos/{REPO}/contents/{PATH}?ref=main'))
text = base64.b64decode(meta['content']).decode('utf-8')

old_inputs = """  workflow_dispatch:
    inputs:
      installer_run_id:
        description: Run holding the tested-windows-setup to audit
        required: true
"""
new_inputs = """  workflow_dispatch:
    inputs:
      installer_run_id:
        description: Run holding the tested-windows-setup to audit
        required: true
      release_tag:
        description: Release tag whose setup.exe must be this exact installer (optional)
        required: false
        default: ""
"""
assert text.count(old_inputs) == 1, 'inputs'
text = text.replace(old_inputs, new_inputs)

anchor = """      - name: Install the build under test
"""
assert text.count(anchor) == 1, 'anchor'

step = """      # The number this run reports belongs to the file people download, so
      # the file is checked rather than assumed: the installer in the artifact
      # must be the one on the release page, byte for byte, or the run stops
      # before it measures anything.
      - name: Check the release asset is this installer
        if: inputs.release_tag != ''
        shell: pwsh
        env:
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          TAG: ${{ inputs.release_tag }}
        run: |
          $ErrorActionPreference = "Stop"
          $bundles = @(Get-ChildItem setup -File -Filter '*-setup.exe')
          if ($bundles.Count -ne 1) { throw 'Expected exactly one installer in the artifact' }
          $artifact = (Get-FileHash $bundles[0].FullName -Algorithm SHA256).Hash.ToLower()
          $published = gh api "repos/$env:GITHUB_REPOSITORY/releases/tags/$env:TAG" --jq '.assets[] | select(.name | endswith("-setup.exe")) | "\(.name) \(.digest)"'
          if (-not $published) { throw "No setup.exe on release $env:TAG" }
          $parts = $published -split ' '
          $digest = ($parts[1] -replace '^sha256:', '')
          "artifact  $artifact"
          "published $digest  ($($parts[0]))"
          if ($artifact -ne $digest) { throw "The release asset is not this installer: $env:TAG" }

"""
text = text.replace(anchor, step + anchor)

payload = {
    'message': 'effects-audit: refuse to run unless the release asset is the audited installer',
    'content': base64.b64encode(text.encode('utf-8')).decode('ascii'),
    'sha': meta['sha'],
    'branch': 'main',
}
with open('/tmp/audit_put.json', 'w') as handle:
    json.dump(payload, handle)
print('patched', len(text))
