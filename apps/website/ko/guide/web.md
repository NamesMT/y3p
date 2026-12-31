# 웹 앱

[web.y3p.app](https://web.y3p.app)은 Chrome 157, Firefox 151, Safari 26 이상에서 오프라인으로도 작동해요. [확장 프로그램](./start.md#choose-an-app)과 동기화할 수 있어요. 웹사이트에 자동 입력하거나 [패스키](./passkeys.md)로 로그인할 수 있는 것은 확장 프로그램뿐이고, 브라우저가 보관함을 삭제할 가능성도 적어요. 다른 점은 [누가 앱을 바꿀 수 있나요?](../security.md#who-can-change-the-app)에 나와 있어요.

## y3p 설치하기 {#install}

::: warning iPhone, iPad, Mac의 Safari에서는 보관함을 만들기 전에 설치하세요
브라우저에서는 7일 동안 방문하지 않으면 보관함이 삭제될 수 있어요. 설치한 앱에는 그런 제한이 없지만, 처음에는 비어 있어요.
:::

[web.y3p.app](https://web.y3p.app)을 연 다음 이렇게 하세요.

| 환경 | 방법 |
|---|---|
| **iPhone 또는 iPad** | **공유 → 홈 화면에 추가** 선택 |
| **Mac의 Safari** | **파일 → Dock에 추가** 선택 |
| **다른 브라우저** | 첫 페이지에서 **PWA로 설치**를 누르거나, 브라우저 메뉴에서 ‘설치’ 또는 ‘홈 화면에 추가’ 찾기 |

이제 새 아이콘으로 y3p를 열고 [첫 보관함을 만드세요](./start.md#first-run). 이미 보관함이 있다면 [백업을 복원](./backup.md#restore)하거나 동기화된 보관함에 참여하세요([다른 기기와 함께](./sync.md#another-device) 또는 [남은 기기가 없는 경우](./sync.md#no-device-left)).

브라우저에서 설치할 수 없어도 탭에서 y3p를 쓸 수 있어요. 그럴수록 백업이 더 중요해요.

## 보관함 지키기 {#keep-your-vault}

저장 공간이 부족하거나 브라우저 데이터를 지울 때처럼, 브라우저는 웹사이트가 저장한 모든 내용을 삭제할 수 있어요. 마스터 비밀번호만으로는 보관함을 되살릴 수 없어요.

그래서 다음 중 하나를 충족할 때까지 y3p는 **이 브라우저가 이 보관함을 삭제할 수 있어요**를 표시해요.

- 복구 키트를 저장했고 y3p가 [백업](./backup.md#export)을 확인했어요. Firefox와 Safari에서는 y3p가 확인할 수 있도록 다운로드한 파일을 다시 선택하세요.
- [동기화](./sync.md)하고 있고, 저장한 키트로 동기화된 사본이 열리는 것을 y3p가 확인했거나 다른 기기에도 보관함이 있어요.

**보관함이 사라졌나요?** 첫 페이지에서 [**백업 복원**](./backup.md#restore)을 선택하세요. 동기화했다면 **동기화된 보관함 참여**를 선택하세요([다른 기기와 함께](./sync.md#another-device) 또는 [남은 기기가 없는 경우](./sync.md#no-device-left)).

## 사용할 때 {#while-you-work}

- 탭마다 따로 잠금을 해제하세요.
- 탭을 새로고침하면 다시 잠겨요.
- y3p는 복사한 탭이 열려 있는 동안에만 클립보드를 지울 수 있고, 그 탭으로 돌아와야만 지워지는 경우가 많아요.
- 새 버전이 준비되면 **업데이트**가 열려 있는 양식을 초안으로 저장하고 보관함을 잠가요.

## 동기화 {#sync}

[동기화](./sync.md)는 확장 프로그램과 같지만 다음 점이 달라요.

- **y3p 서버**는 기본적으로 웹 앱을 허용해요. `--origins`를 바꿨다면 `https://web.y3p.app`을 포함하세요.
- **Google Drive 및 OneDrive**는 약 1시간마다 다시 로그인하라고 해요. 각각 별도의 창이 열려요. 로그인할 때까지 변경사항은 이 기기에 남아요. iPhone에서는 홈 화면 앱에서 로그인하는 데 실패할 수 있어요. iPhone에서도 y3p 서버나 S3는 그 창 없이 작동해요.
- **S3 호환 저장소**는 버킷에 이 CORS 규칙이 필요해요. 접근하려면 여전히 키가 필요해요.

```json
[
  {
    "AllowedOrigins": ["https://web.y3p.app"],
    "AllowedMethods": ["GET", "PUT", "DELETE"],
    "AllowedHeaders": ["authorization", "content-type", "if-match", "if-none-match", "x-amz-content-sha256", "x-amz-date"],
    "ExposeHeaders": ["ETag"],
    "MaxAgeSeconds": 3600
  }
]
```
