# 모바일 기획·시안 HTML 생성기 (출력: mockup.html)
P={'back':'M15 5l-7 7 7 7','search':'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5','more':'M5 12h.01M12 12h.01M19 12h.01','share':'M12 15V3M8 7l4-4 4 4M5 12v8h14v-8',
'pen':'M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3','mask':'M4 7h16v10H4zM8 12h8','pages':'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z','tool':'M4 7h16M4 12h16M4 17h16',
'file':'M6 3h8l5 5v13H6zM14 3v5h5','merge':'M6 4v5l6 5 6-5V4M12 14v6','scan':'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M4 12h16','zip':'M12 3v6M9 6l3 3 3-3M12 21v-6M9 18l3-3 3 3M4 12h16',
'lock':'M6 11h12v9H6zM9 11V8a3 3 0 0 1 6 0v3','erase':'M5 15l9-10 5 5-9 10H7zM12 20h8','stamp':'M9 4h6l-1 8h-4zM5 16h14v4H5z','text':'M5 6h14M12 6v13','check':'M5 12l4 4 10-10','rot':'M19 12a7 7 0 1 1-2-5M19 3v5h-5','trash':'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13','plus':'M12 5v14M5 12h14','split':'M12 20v-6l-6-5V4M12 14l6-5V4'}
def ic(n): return f'<svg viewBox="0 0 24 24"><path d="{P[n]}"/></svg>'
def bar(t,r=(),back=True): return f'<header>{ic("back") if back else ""}<b>{t}</b>{"".join(ic(x) for x in r)}</header>'
def nav(items,on=None): return '<nav>'+''.join(f'<span class="{"on" if l==on else ""}">{ic(i)}{l}</span>' for i,l in items)+'</nav>'
def lines(n=9,extra=''): return '<div class="paper"><h5>근로 조건 확인서</h5>'+''.join(f'<i style="width:{w}%"></i>' for w in ([96,88,92,70,94,85,60,90,78,93,66,89][:n]))+extra+'</div>'
def row(i,a,b): return f'<div class="row">{ic(i)}<div><b>{a}</b><small>{b}</small></div></div>'
VN=[('pen','서명·글자'),('mask','마스킹'),('pages','쪽 정리'),('tool','도구')]
S=[]
S.append(('1. 홈','파일 열기와 최근 문서',bar('모두의 PDF',('more',),False)+'<main><button class="pri">PDF 열기</button><div class="two"><button>'+ic('scan')+'스캔해서 만들기</button><button>'+ic('merge')+'여러 파일 합치기</button></div><h6>최근 문서</h6>'+row('file','근로 조건 확인서.pdf','오늘, 3쪽, 420KB')+row('file','관리비 고지서.pdf','어제, 1쪽, 180KB')+row('file','여행 일정표.pdf','12월 20일, 6쪽, 2.1MB')+'<p>문서는 이 휴대폰 안에서만 처리합니다.</p></main>'))
S.append(('2. 보기','카톡·메일에서 "모두의 PDF로 열기"',bar('근로 조건 확인서',('search','share','more'))+'<main class="desk">'+lines(11)+'<em>1 / 3</em></main>'+nav(VN)))
S.append(('3. 검색·목차','결과를 누르면 그 쪽으로 이동',bar('근무',('more',))+'<main><div class="seg"><span class="on">검색 3건</span><span>목차</span></div><div class="res"><small>1쪽</small><mark>근무</mark> 장소는 본사로 한다</div><div class="res"><small>2쪽</small><mark>근무</mark> 시간은 09:00부터 18:00까지</div><div class="res"><small>3쪽</small>휴일 <mark>근무</mark>는 사전에 협의한다</div></main>'))
S.append(('4. 서명·글자','넣고 끌어 옮긴 뒤 바로 저장',bar('서명·글자',('check',))+'<main class="desk">'+lines(7,'<div class="sign">홍길동</div>')+'</main>'+nav([('pen','서명'),('stamp','도장'),('text','글자'),('check','체크')],'서명')))
S.append(('5. 마스킹','주민번호·전화번호는 자동으로 후보 표시',bar('마스킹',('check',))+'<main class="desk">'+lines(3,'<div class="blk"></div><i style="width:80%"></i><div class="cand">010-0000-0000</div><i style="width:90%"></i><i style="width:64%"></i>')+'<div class="sheet"><b>개인정보 후보 2건</b><div class="chips"><span class="on">주민번호 1</span><span class="on">전화번호 1</span></div><button class="pri">가리고 안전 저장</button></div></main>'+nav([('mask','직접 가리기'),('search','자동 찾기'),('erase','숨은 정보 제거')],'자동 찾기')))
S.append(('6. 쪽 정리','길게 눌러 순서 바꾸기',bar('2쪽 선택',('check',))+'<main><div class="grid">'+''.join(f'<div class="th{" on" if n==2 else ""}"><i></i><i></i><i></i><i></i><small>{n}</small></div>' for n in range(1,7))+'</div></main>'+nav([('rot','회전'),('trash','삭제'),('split','나누기'),('plus','추가')])))
S.append(('7. 도구','합치기·스캔·압축·암호',bar('도구')+'<main>'+row('merge','합치기','다른 PDF나 사진을 뒤에 붙입니다.')+row('scan','카메라 스캔','테두리를 잡아 PDF로 만듭니다.')+row('zip','압축','용량을 줄여 새 파일로 저장합니다.')+row('lock','암호 설정·해제','아는 암호로만 해제합니다.')+row('erase','숨은 정보 제거','작성자, 메모, 첨부를 지웁니다.')+row('text','글자 인식(OCR)','스캔 문서를 검색할 수 있게 만듭니다.')+'</main>'))
S.append(('8. 저장·공유','원본은 덮어쓰지 않음',bar('저장')+'<main><label>파일 이름</label><div class="field">근로 조건 확인서_서명.pdf</div><p>원본 파일은 그대로 두고 새 파일로 저장합니다.</p><button class="pri">저장하고 공유</button><button>휴대폰에 저장만</button></main>'))
CSS='''
:root{--bg:#f2f2f7;--card:#fff;--fill:#e6e6eb;--line:#dcdce2;--text:#1c1c1e;--sub:#66666b;--blue:#0a6fe0;--on:#fff;--desk:#d5d6dc;--paper:#fff;--ink:#232326;--pline:#c4c4ca;--pen:#14264f}
[data-theme=dark]{--bg:#000;--card:#1c1c1e;--fill:#333336;--line:#3a3a3d;--text:#f5f5f7;--sub:#a1a1a8;--blue:#409cff;--on:#06101f;--desk:#0e0e10}
*{box-sizing:border-box;margin:0;padding:0}body{background:var(--bg);color:var(--text);font:14px/1.5 Pretendard,"Noto Sans CJK KR",system-ui,sans-serif;padding:24px;word-break:keep-all}
h1{font-size:24px}h2{font-size:18px;margin:28px 0 12px}.top{display:flex;justify-content:space-between;align-items:center;gap:12px}
.phones{display:flex;flex-wrap:wrap;gap:24px}figure{width:360px;max-width:100%}figcaption{margin-bottom:8px}figcaption small{display:block;color:var(--sub)}
.ph{height:700px;border:1px solid var(--line);border-radius:28px;overflow:hidden;display:flex;flex-direction:column;background:var(--bg)}
svg{width:22px;height:22px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round;flex:none}
header{display:flex;align-items:center;gap:14px;padding:16px;background:var(--card)}header b{flex:1;font-size:17px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
main{flex:1;padding:16px;display:flex;flex-direction:column;gap:10px;position:relative;overflow:hidden}main.desk{background:var(--desk)}
nav{display:flex;justify-content:space-around;background:var(--card);padding:10px 4px 14px;border-top:1px solid var(--line)}nav span{display:flex;flex-direction:column;align-items:center;gap:3px;font-size:11px;color:var(--sub)}nav span.on{color:var(--blue)}
button{display:flex;justify-content:center;align-items:center;gap:6px;min-height:46px;border-radius:99px;border:1px solid var(--line);background:var(--card);color:var(--text);font:600 14px inherit;font-family:inherit;padding:0 14px}button.pri{background:var(--blue);border-color:var(--blue);color:var(--on)}
.two{display:grid;grid-template-columns:1fr 1fr;gap:8px}.two button{font-size:12px;padding:0 6px}h6{font-size:13px;color:var(--sub);margin-top:8px}p{font-size:12px;color:var(--sub)}
.row,.res,.field{background:var(--card);border-radius:14px;padding:12px 14px}.row{display:flex;gap:12px;align-items:center}.row b{display:block;font-weight:600}small{color:var(--sub);font-size:12px}.res small{display:block}
mark{background:#ffe27a;color:#232326}.seg,.chips{display:flex;gap:6px}.seg{background:var(--fill);border-radius:99px;padding:3px}.seg span{flex:1;text-align:center;padding:5px;border-radius:99px}.seg .on{background:var(--card);font-weight:600}
.chips span{border:1px solid var(--line);border-radius:99px;padding:4px 12px;font-size:12px}.chips .on{background:var(--blue);color:var(--on);border-color:var(--blue)}
.paper{background:var(--paper);color:var(--ink);padding:22px 20px;border-radius:4px;display:flex;flex-direction:column;gap:14px}.paper h5{font-size:15px;text-align:center}.paper i,.th i{height:6px;background:var(--pline);border-radius:3px;display:block}
.sign{align-self:flex-end;font:italic 30px "Nanum Pen Script",cursive;color:var(--pen);border:1.5px dashed #0a6fe0;padding:4px 22px}.blk{height:20px;width:55%;background:#111}.cand{background:rgba(255,59,48,.2);border:1.5px solid #d92d22;align-self:flex-start;padding:0 6px}
.sheet{position:absolute;left:0;right:0;bottom:0;background:var(--card);border-radius:20px 20px 0 0;padding:16px;display:flex;flex-direction:column;gap:10px}
em{align-self:center;font-style:normal;font-size:12px;background:var(--card);padding:3px 12px;border-radius:99px}
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}.th{background:var(--paper);aspect-ratio:3/4;padding:12px 10px;display:flex;flex-direction:column;gap:9px;border-radius:6px;border:3px solid transparent}.th.on{border-color:var(--blue)}.th small{margin-top:auto;text-align:center;color:#66666b}
.plan{max-width:760px;background:var(--card);border-radius:20px;padding:6px 20px 18px}.plan h3{font-size:15px;margin:16px 0 4px}.plan ul,.plan ol{padding-left:20px}
'''
PLAN='''
<h3>목표</h3><p>PC판 "모두의 PDF"의 휴대폰판. 받은 PDF를 열고, 서명하고, 개인정보를 가리고, 합쳐서 바로 보냅니다. 문서는 휴대폰 밖으로 나가지 않습니다.</p>
<h3>첫 버전 범위</h3><ul><li>보기·검색·목차, 다른 앱에서 열기</li><li>서명·도장·글자·체크, 저장 후 공유</li><li>마스킹(자동 찾기와 직접 가리기), 암호 설정·해제, 숨은 정보 제거</li><li>합치기·나누기·회전·삭제·순서, 사진과 카메라 스캔, 압축</li><li>OCR: 스캔 문서의 한글·영문 인식, 검색할 수 있는 PDF로 저장</li></ul>
<h3>첫 버전에서 빼는 것</h3><p>Word·PowerPoint 변환, 표를 Excel로, 두 문서 비교, 일괄 처리, 호환 열기(pypdf).</p>
<h3>구조</h3><ul><li>Flutter 화면 + PC판 Rust 엔진(flutter_rust_bridge 연결), PDFium 안드로이드 빌드</li><li>기존 저장소에 mobile 폴더를 두고 엔진을 같이 씁니다. MIT 공개</li><li>서명 보관은 Android Keystore로 암호화</li><li>카메라 스캔은 Google ML Kit 문서 스캐너(Google Play 서비스 필요)</li><li>Android 10 이상, arm64</li><li>네트워크는 GitHub 업데이트 확인과 내려받기만. 설치할 때 "출처를 알 수 없는 앱" 허용이 한 번 필요</li></ul>
<h3>기술 시험 결과 (12/28, x86_64 에뮬레이터, Android 15)</h3><ul><li>PC판 엔진: 3쪽 PDF 열기, 한 쪽 그리기(49~64ms), 한글 글자 읽기 통과</li><li>qpdf 12.3.2: 빌드, 실행, 암호 설정과 해제 통과</li><li>OCR(깨끗한 합성 스캔 1장): ML Kit은 6줄 정확, Tesseract는 제목·이름 줄 누락과 글자 일부 잘림</li><li>arm64 APK 빌드 통과(약 54MB), 실기기 실행은 미확인</li></ul>
<h3>남은 위험</h3><ul><li>OCR 선택: ML Kit은 문서는 보내지 않지만 사용 통계·기기 정보를 Google로 보냄</li><li>사진으로 찍은 문서의 인식률, 큰 문서의 속도와 메모리</li></ul>
<h3>순서 (공개는 다섯 묶음이 다 된 뒤 한 번)</h3><ol><li>기술 시험: 휴대폰 화면에 PDF 한 쪽 그리기, qpdf 빌드</li><li>보기·검색</li><li>서명·글자</li><li>마스킹·보안</li><li>합치기·스캔·OCR</li><li>S25 실기기 확인, APK 릴리스와 업데이트 흐름 확인</li></ol>
'''
ph=''.join(f'<figure><figcaption><b>{t}</b><small>{d}</small></figcaption><div class="ph">{h}</div></figure>' for t,d,h in S)
open('mockup.html','w').write(f'<!doctype html><html lang="ko" data-theme="light"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>모두의 PDF 모바일 기획</title><style>{CSS}</style><body><div class="top"><h1>모두의 PDF 모바일 기획·시안</h1><button onclick="d=document.documentElement;d.dataset.theme=d.dataset.theme==\'dark\'?\'light\':\'dark\'">라이트/다크</button></div><h2>화면</h2><div class="phones">{ph}</div><h2>기획</h2><div class="plan">{PLAN}</div>')
