# 라이선스 파일이 없는 크레이트의 글을 원래 저장소의 그 커밋에서 받는다.
import json
import sys
import urllib.error
import urllib.request
from pathlib import Path

NAMES = ('LICENSE', 'LICENSE-MIT', 'LICENSE.md', 'LICENSE-APACHE', 'LICENSE-ZLIB')
TERMS = ('Permission is hereby granted', 'Redistribution and use')


def get(url):
    try:
        with urllib.request.urlopen(url) as answer:
            return answer.read().decode('utf-8', 'replace').strip()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def upstream_text(package, mit):
    folder = Path(package['manifest_path']).parent
    info = json.loads((folder / '.cargo_vcs_info.json').read_text(encoding='utf-8'))
    # libappindicator-sys는 repository가 비어 있다.
    repository = package['repository'] or 'https://github.com/tauri-apps/libappindicator-rs'
    raw = repository.rstrip('/').removesuffix('.git').replace('//github.com/', '//raw.githubusercontent.com/')
    found = []
    for sub in (info.get('path_in_vcs', ''), ''):
        urls = ('/'.join(filter(None, (raw, info['git']['sha1'], sub, name))) for name in NAMES)
        found = [text for text in map(get, urls) if text]
        if found:
            break
    text = '\n\n'.join(found)
    if any(term in ' '.join(text.split()) for term in TERMS):
        return text
    # objc2 계열은 저장소에도 링크뿐인 LICENSE.md만 있어 표준 MIT 글을 덧붙인다.
    if found and 'MIT' in package['license']:
        holders = ', '.join(package['authors']) or f"the {package['name']} authors ({repository})"
        return text + '\n\n' + mit.replace('<year> <copyright holders>', holders)
    sys.exit(f"라이선스 글이 없는 크레이트: {package['name']} ({package['license']})")
