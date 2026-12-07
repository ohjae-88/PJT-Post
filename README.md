# 등기 우편 추적 (post-tracker)

우체국 공공데이터 **우체국 통합배송조회**(getLongitudinalCombinedList, 기술문서 20190311 기준) API로 등기 우편의 배송 상태를 조회하는 Windows 프로그램입니다.
`dist\post-tracker.exe` 하나로 동작합니다. 더블클릭하면 화면이 열리고, 인자를 주면 명령줄로 동작합니다.

## 처음 한 번

1. 공공데이터포털(data.go.kr)에서 "우정사업본부_우체국 통합배송조회"를 활용 신청해 일반 인증키를 받습니다.
2. 프로그램 위쪽 **[🔑 서비스키]**에 붙여넣습니다. 우체국에 한 번 확인한 뒤 이 PC에 잠가 저장합니다(Windows DPAPI, `.env` 불필요).

## 화면

- **등기 목록**: 왼쪽에 등록 목록(예: 11월 고지서 발송분)이 있고, **통합**을 누르면 모든 목록을 함께 봅니다.
  목록 이름은 두 번 눌러 고칩니다. [엑셀에서 목록 만들기]로 우체국 "등기발송내역" 엑셀을 그대로 목록으로 만들 수 있습니다(수취인은 메모로 들어감).
- **[전체 조회]**: 지금 보는 목록(또는 통합)의 모든 건을 다시 조회합니다.
- **[선택 조회 ▾]**: 배송상태를 골라 그 상태인 것만 조회합니다. 마지막에 고른 상태는 다음에도 골라져 있습니다.
- **엑셀 일괄 조회**: 엑셀을 끌어다 놓으면 같은 폴더에 `원래이름_조회결과_날짜.xlsx`를 만듭니다(원본은 고치지 않음).
  원래 열 오른쪽에 결과 열이 붙고 '요약'·'처리이력' 시트가 함께 생깁니다. [양식 만들기]로 빈 입력 양식을 만듭니다.

## 배송상태

| 상태 | 뜻 |
|---|---|
| 배달완료-배달 | 받는 분에게 직접 전함 |
| 배달완료-수취인투함 | 선택등기를 우편함에 넣음(**완료**로 봄) |
| 배송중 | 접수·이동·배달 준비 |
| 미배달·반송 | 반송, 수취인불명, 수취거절 등 확인이 필요한 건 |
| 조회 실패 | 키 오류, 번호 없음, 연결 실패 |
| 미조회 | 등록만 하고 아직 조회하지 않음 |

"수취인투함"은 처리현황·상세 설명·배달 상태 어디에 나와도 완료로 봅니다.

## 명령줄

```
post-tracker track 1234567890123 [번호…]
post-tracker batch 등기발송내역.xlsx [-o 결과.xlsx]
post-tracker template 양식.xlsx
post-tracker key <서비스키>      (key --clear: 지움)
```

## 저장 위치

`%APPDATA%\post-tracker\` — `key.bin`(잠근 서비스키), `data.json`(등록 목록·마지막 조회 결과·선택 조회 설정)

## 빌드

```
powershell -ExecutionPolicy Bypass -File scripts\build.ps1
```

- Tauri 2 + Rust(`app/`), 화면 React + antd(`ui/`). 디자인은 PJT Block `디자인_전달`의 theme.css·antd-theme.ts·mode.ts.
- 빌드 폴더 `C:\cargo-target-post` (이 PC는 `CARGO_TARGET_DIR`이 `C:\cargo-target`로 잡혀 있어 스크립트가 덮어씀).
- Visual C++ 런타임은 정적 포함(`.cargo/config.toml`). 화면은 Windows 11에 들어 있는 WebView2를 씁니다.

## 조회 API

1순위는 통합배송조회(`header`의 successYN·errorMessage, `trackInfo`의 senderName·senderData·receiveName·receiveDate·trackState·expressType, `detaileTrackList`의 sortNo·date·time·statue·locaiont·remark)입니다.
키가 그 서비스에 등록되지 않았다고 나오면 국내우편물 종적조회(getLongitudinalDomesticList)로 한 번 더 물어보고, 맞은 쪽을 기억합니다.
칸 이름은 `app/src/epost.rs`의 이름 목록에서 고칩니다.
