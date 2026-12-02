# lms_test_overviews

## Description

テスト概要のスナップショット。取得ごとに追記し、テストの問題や解答は保存しない

<details>
<summary><strong>Table Definition</strong></summary>

```sql
CREATE TABLE lms_test_overviews (
    -- テスト概要のスナップショット。取得ごとに追記し、テストの問題や解答は保存しない
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    lms_material_id TEXT NOT NULL, -- 取得対象のLMS教材ID
    status TEXT NOT NULL CHECK (status IN ('not-started', 'in-progress', 'completed', 'unknown')), -- 取得時の実施状況：not-started（未実施）、in-progress（実施中）、completed（実施済み）、unknown（不明）
    question_count INTEGER CHECK (typeof(question_count) = 'integer' AND question_count BETWEEN 0 AND 4294967295 OR question_count IS NULL), -- 問題数。不明・未掲載の場合はNULL
    maximum_score REAL CHECK (maximum_score BETWEEN 0 AND 1.7976931348623157e308), -- 満点（点）。不明・未掲載の場合はNULL
    time_limit_minutes INTEGER CHECK (typeof(time_limit_minutes) = 'integer' AND time_limit_minutes BETWEEN 0 AND 4294967295 OR time_limit_minutes IS NULL), -- 制限時間（分）。不明・未掲載の場合はNULL
    opens_at INTEGER, -- 公開開始時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    closes_at INTEGER, -- 公開終了時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    results_available_at INTEGER, -- 結果公開時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    submission_due_at INTEGER, -- テストの提出期限（Unixミリ秒）。公開終了時刻とは別項目。不明・未掲載の場合はNULL
    attempt_number INTEGER CHECK (typeof(attempt_number) = 'integer' AND attempt_number BETWEEN 0 AND 4294967295 OR attempt_number IS NULL), -- LMSに表示された今回の実施回次。不明・未掲載の場合はNULL
    remaining_attempts INTEGER CHECK (typeof(remaining_attempts) = 'integer' AND remaining_attempts BETWEEN 0 AND 4294967295 OR remaining_attempts IS NULL), -- 残りの実施回数。残り0回と、不明・未掲載を表すNULLを区別する
    precautions TEXT, -- テスト概要に表示された注意事項。不明・未掲載の場合はNULL
    CHECK (opens_at IS NULL OR closes_at IS NULL OR closes_at >= opens_at)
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
| status | TEXT |  | false |  |  | 取得時の実施状況：not-started（未実施）、in-progress（実施中）、completed（実施済み）、unknown（不明） |
| question_count | INTEGER |  | true |  |  | 問題数。不明・未掲載の場合はNULL |
| maximum_score | REAL |  | true |  |  | 満点（点）。不明・未掲載の場合はNULL |
| time_limit_minutes | INTEGER |  | true |  |  | 制限時間（分）。不明・未掲載の場合はNULL |
| opens_at | INTEGER |  | true |  |  | 公開開始時刻（Unixミリ秒）。不明・未掲載の場合はNULL |
| closes_at | INTEGER |  | true |  |  | 公開終了時刻（Unixミリ秒）。不明・未掲載の場合はNULL |
| results_available_at | INTEGER |  | true |  |  | 結果公開時刻（Unixミリ秒）。不明・未掲載の場合はNULL |
| submission_due_at | INTEGER |  | true |  |  | テストの提出期限（Unixミリ秒）。公開終了時刻とは別項目。不明・未掲載の場合はNULL |
| attempt_number | INTEGER |  | true |  |  | LMSに表示された今回の実施回次。不明・未掲載の場合はNULL |
| remaining_attempts | INTEGER |  | true |  |  | 残りの実施回数。残り0回と、不明・未掲載を表すNULLを区別する |
| precautions | TEXT |  | true |  |  | テスト概要に表示された注意事項。不明・未掲載の場合はNULL |

## Viewpoints

| Name | Definition |
| ---- | ---------- |
| [KU-LMS](viewpoint-lms.md) | KU-LMS archive tables |

## Constraints

| Name | Type | Definition |
| ---- | ---- | ---------- |
| id | PRIMARY KEY | PRIMARY KEY (id) |
| sqlite_autoindex_lms_test_overviews_1 | PRIMARY KEY | PRIMARY KEY (id) |
| - | CHECK | CHECK (retrieved_at >= 0) |
| - | CHECK | CHECK (timestamp_millis >= retrieved_at) |
| - | CHECK | CHECK (timestamp_counter >= 0) |
| - | CHECK | CHECK (status IN ('not-started', 'in-progress', 'completed', 'unknown')) |
| - | CHECK | CHECK (typeof(question_count) = 'integer' AND question_count BETWEEN 0 AND 4294967295 OR question_count IS NULL) |
| - | CHECK | CHECK (maximum_score BETWEEN 0 AND 1.7976931348623157e308) |
| - | CHECK | CHECK (typeof(time_limit_minutes) = 'integer' AND time_limit_minutes BETWEEN 0 AND 4294967295 OR time_limit_minutes IS NULL) |
| - | CHECK | CHECK (typeof(attempt_number) = 'integer' AND attempt_number BETWEEN 0 AND 4294967295 OR attempt_number IS NULL) |
| - | CHECK | CHECK (typeof(remaining_attempts) = 'integer' AND remaining_attempts BETWEEN 0 AND 4294967295 OR remaining_attempts IS NULL) |
| - | CHECK | CHECK (opens_at IS NULL OR closes_at IS NULL OR closes_at >= opens_at) |

## Indexes

| Name | Definition |
| ---- | ---------- |
| lms_test_overviews_material | CREATE INDEX lms_test_overviews_material ON lms_test_overviews(lms_material_id, timestamp_millis, timestamp_counter, id) |
| sqlite_autoindex_lms_test_overviews_1 | PRIMARY KEY (id) |

## Relations

```mermaid
erDiagram


"lms_test_overviews" {
  TEXT id PK
  INTEGER retrieved_at
  INTEGER timestamp_millis
  INTEGER timestamp_counter
  TEXT lms_material_id
  TEXT status
  INTEGER question_count
  REAL maximum_score
  INTEGER time_limit_minutes
  INTEGER opens_at
  INTEGER closes_at
  INTEGER results_available_at
  INTEGER submission_due_at
  INTEGER attempt_number
  INTEGER remaining_attempts
  TEXT precautions
}
```

---

> Generated by [tbls](https://github.com/k1LoW/tbls)
