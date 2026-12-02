# lms_report_details

## Description

レポート詳細のスナップショット。取得ごとに追記する

<details>
<summary><strong>Table Definition</strong></summary>

```sql
CREATE TABLE lms_report_details (
    -- レポート詳細のスナップショット。取得ごとに追記する
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    lms_material_id TEXT NOT NULL, -- 取得対象のLMS教材ID
    prompt_html TEXT, -- 課題本文のHTML。取得できない場合はNULL
    status TEXT NOT NULL CHECK (status IN ('unviewed', 'unsubmitted', 'submitted', 'resubmission-required', 'evaluated', 'unknown')), -- 提出状態：unviewed、unsubmitted、submitted、resubmission-required、evaluated、unknown
    submission_period_kind TEXT NOT NULL CHECK (submission_period_kind IN ('at', 'unlisted', 'unknown')), -- 提出期間の区分：at（開始または締切あり）、unlisted（掲載なし）、unknown（不明）
    submission_starts_at INTEGER, -- 提出開始時刻（Unixミリ秒）。開始が不明・未掲載の場合はNULL
    submission_due_at INTEGER, -- 提出締切時刻（Unixミリ秒）。締切が不明・未掲載の場合はNULL
    correction_mode TEXT NOT NULL CHECK (correction_mode IN ('unknown', 'not-allowed', 'unlimited', 'limited')), -- 修正条件：unknown（不明）、not-allowed（不可）、unlimited（無制限）、limited（回数制限）
    correction_limit INTEGER CHECK (correction_limit >= 0), -- 修正回数の上限（0以上）。correction_modeがlimitedの場合のみ値を持つ
    text_answer_allowed BOOLEAN CHECK (text_answer_allowed IN (0, 1)), -- テキスト回答を許可するか（0＝不可、1＝可、NULL＝不明）
    file_answer_allowed BOOLEAN CHECK (file_answer_allowed IN (0, 1)), -- ファイル回答を許可するか（0＝不可、1＝可、NULL＝不明）
    max_total_file_bytes INTEGER CHECK (max_total_file_bytes >= 0), -- 提出ファイルの合計サイズ上限（バイト）。不明の場合はNULL
    CHECK (
        (submission_period_kind = 'at' AND (submission_starts_at IS NOT NULL OR submission_due_at IS NOT NULL))
        OR (submission_period_kind IN ('unlisted', 'unknown') AND submission_starts_at IS NULL AND submission_due_at IS NULL)
    ),
    CHECK (submission_starts_at IS NULL OR submission_due_at IS NULL OR submission_due_at >= submission_starts_at),
    CHECK ((correction_mode = 'limited') = (correction_limit IS NOT NULL))
)
```

</details>

## Columns

| Name | Type | Default | Nullable | Children | Parents | Comment |
| ---- | ---- | ------- | -------- | -------- | ------- | ------- |
| id | TEXT |  | false |  |  | 種類ごとに独立した、端末間で一意な取得ID（UUID） |
| retrieved_at | INTEGER |  | false |  |  | 取得時刻（Unixミリ秒）。表示用の日時 |
| timestamp_millis | INTEGER |  | false |  |  | 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する |
| timestamp_counter | INTEGER |  | false |  |  | 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める |
| lms_material_id | TEXT |  | false |  |  | 取得対象のLMS教材ID |
| prompt_html | TEXT |  | true |  |  | 課題本文のHTML。取得できない場合はNULL |
| status | TEXT |  | false |  |  | 提出状態：unviewed、unsubmitted、submitted、resubmission-required、evaluated、unknown |
| submission_period_kind | TEXT |  | false |  |  | 提出期間の区分：at（開始または締切あり）、unlisted（掲載なし）、unknown（不明） |
| submission_starts_at | INTEGER |  | true |  |  | 提出開始時刻（Unixミリ秒）。開始が不明・未掲載の場合はNULL |
| submission_due_at | INTEGER |  | true |  |  | 提出締切時刻（Unixミリ秒）。締切が不明・未掲載の場合はNULL |
| correction_mode | TEXT |  | false |  |  | 修正条件：unknown（不明）、not-allowed（不可）、unlimited（無制限）、limited（回数制限） |
| correction_limit | INTEGER |  | true |  |  | 修正回数の上限（0以上）。correction_modeがlimitedの場合のみ値を持つ |
| text_answer_allowed | BOOLEAN |  | true |  |  | テキスト回答を許可するか（0＝不可、1＝可、NULL＝不明） |
| file_answer_allowed | BOOLEAN |  | true |  |  | ファイル回答を許可するか（0＝不可、1＝可、NULL＝不明） |
| max_total_file_bytes | INTEGER |  | true |  |  | 提出ファイルの合計サイズ上限（バイト）。不明の場合はNULL |

## Viewpoints

| Name | Definition |
| ---- | ---------- |
| [KU-LMS](viewpoint-lms.md) | KU-LMS archive tables |

## Constraints

| Name | Type | Definition |
| ---- | ---- | ---------- |
| id | PRIMARY KEY | PRIMARY KEY (id) |
| sqlite_autoindex_lms_report_details_1 | PRIMARY KEY | PRIMARY KEY (id) |
| - | CHECK | CHECK (retrieved_at >= 0) |
| - | CHECK | CHECK (timestamp_millis >= retrieved_at) |
| - | CHECK | CHECK (timestamp_counter >= 0) |
| - | CHECK | CHECK (status IN ('unviewed', 'unsubmitted', 'submitted', 'resubmission-required', 'evaluated', 'unknown')) |
| - | CHECK | CHECK (submission_period_kind IN ('at', 'unlisted', 'unknown')) |
| - | CHECK | CHECK (correction_mode IN ('unknown', 'not-allowed', 'unlimited', 'limited')) |
| - | CHECK | CHECK (correction_limit >= 0) |
| - | CHECK | CHECK (text_answer_allowed IN (0, 1)) |
| - | CHECK | CHECK (file_answer_allowed IN (0, 1)) |
| - | CHECK | CHECK (max_total_file_bytes >= 0) |
| - | CHECK | CHECK ( (submission_period_kind = 'at' AND (submission_starts_at IS NOT NULL OR submission_due_at IS NOT NULL)) OR (submission_period_kind IN ('unlisted', 'unknown') AND submission_starts_at IS NULL AND submission_due_at IS NULL) ) |
| - | CHECK | CHECK (submission_starts_at IS NULL OR submission_due_at IS NULL OR submission_due_at >= submission_starts_at) |
| - | CHECK | CHECK ((correction_mode = 'limited') = (correction_limit IS NOT NULL)) |

## Indexes

| Name | Definition |
| ---- | ---------- |
| lms_report_details_material | CREATE INDEX lms_report_details_material ON lms_report_details(lms_material_id, timestamp_millis, timestamp_counter, id) |
| sqlite_autoindex_lms_report_details_1 | PRIMARY KEY (id) |

## Relations

```mermaid
erDiagram


"lms_report_details" {
  TEXT id PK
  INTEGER retrieved_at
  INTEGER timestamp_millis
  INTEGER timestamp_counter
  TEXT lms_material_id
  TEXT prompt_html
  TEXT status
  TEXT submission_period_kind
  INTEGER submission_starts_at
  INTEGER submission_due_at
  TEXT correction_mode
  INTEGER correction_limit
  BOOLEAN text_answer_allowed
  BOOLEAN file_answer_allowed
  INTEGER max_total_file_bytes
}
```

---

> Generated by [tbls](https://github.com/k1LoW/tbls)
