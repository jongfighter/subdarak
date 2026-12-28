# 설치 파일에 함께 담는 남의 것의 고지문을 한 파일로 모은다.
# notices.py <빌드 대상> <결과 파일> <고지문 파일>...  (파일 이름이 제목이 된다)
import json
import re
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path

BSD_3 = """Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""

ROOT = Path(__file__).resolve().parent.parent
target, out = sys.argv[1], Path(sys.argv[2])


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, encoding='utf-8')


def read(path):
    return Path(path).read_text(encoding='utf-8', errors='replace').strip()


docs = Path(run('rustc', '--print', 'sysroot').strip()) / 'share/doc/rust'


def standard_text(package):
    """크레이트에 라이선스 글이 없으면 표준 글에 만든 사람을 적는다."""
    holders = ', '.join(package['authors']) or f"the {package['name']} authors ({package['repository']})"
    if 'MIT' in package['license']:
        return read(docs / 'licenses/MIT.txt').replace('<year> <copyright holders>', holders)
    if package['license'] == 'BSD-3-Clause':
        return f'Copyright (c) {holders}\n\n{BSD_3.strip()}'
    sys.exit(f"라이선스 글이 없는 크레이트: {package['name']} ({package['license']})")


def crates():
    """subdarak-cli와 subdarak에 들어가는 크레이트를 같은 글끼리 묶는다."""
    meta = json.loads(run('cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform', target))
    tree = run('cargo', 'tree', '--locked', '-p', 'app', '-p', 'gui', '-e', 'normal,no-proc-macro',
               '--target', target, '--prefix', 'none', '-f', '{p}')
    used = {tuple(line.replace(' v', ' ', 1).split()[:2]) for line in tree.splitlines() if line.strip()}
    groups = {}
    for p in meta['packages']:
        if p['source'] is None or (p['name'], p['version']) not in used:
            continue
        files = sorted(Path(p['manifest_path']).parent.iterdir())
        text = '\n\n'.join(read(f) for f in files
                           if f.is_file() and re.match(r'(?i)licen[sc]e|copying|copyright|unlicense|notice', f.name))
        line = f"{p['name']} {p['version']} ({p['license']}) source: https://crates.io/crates/{p['name']}/{p['version']}"
        groups.setdefault(text or standard_text(p), []).append(line)
    return '\n\n'.join('\n'.join(sorted(lines)) + '\n\n' + text for text, lines in groups.items())


class Text(HTMLParser):
    def __init__(self):
        super().__init__()
        self.parts, self.pre = [], False

    def handle_starttag(self, tag, attrs):
        self.pre = self.pre or tag == 'pre'

    def handle_endtag(self, tag):
        self.pre = self.pre and tag != 'pre'

    def handle_data(self, data):
        self.parts.append(data if self.pre else re.sub(r'\s*\n\s*', '\n', data))


def rust_std():
    parser = Text()
    parser.feed(read(docs / 'COPYRIGHT-library.html').split('<body>', 1)[-1])
    return re.sub(r'\n{3,}', '\n\n', ''.join(parser.parts)).strip()


sections = [(Path(f).name, read(f)) for f in sys.argv[3:]]
if 'windows' in target:
    sections.append(('Microsoft Edge WebView2 loader', read(ROOT / 'bundle/webview2-LICENSE.txt')))
sections.append(('Rust crates', crates()))
sections.append(('Rust standard library', rust_std()))

head = 'subdarak is MIT-0. This file holds the notices of the third-party software shipped with it.\n'
body = ''.join(f"\n{'=' * 78}\n{title}\n{'=' * 78}\n\n{text}\n" for title, text in sections)
out.write_text(head + body, encoding='utf-8')
