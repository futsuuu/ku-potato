CREATE TABLE IF NOT EXISTS archive_state (
    -- 取得履歴と保存ファイル情報の更新順序を採番する論理時計。端末間で共有しないローカル状態
    singleton INTEGER PRIMARY KEY NOT NULL CHECK (singleton = 1), -- 常に1。DBごとに1行だけ保持する
    clock_millis INTEGER NOT NULL CHECK (clock_millis >= 0), -- 最後に採番した論理時計の時刻部分（Unixミリ秒）。実時計が戻っても減らさない
    clock_counter INTEGER NOT NULL CHECK (clock_counter >= 0) -- 論理時計の同一時刻内の連番。時刻部分を更新したら0に戻す
);
INSERT INTO archive_state(singleton, clock_millis, clock_counter)
VALUES (1, 0, 0) ON CONFLICT(singleton) DO NOTHING;

CREATE TABLE IF NOT EXISTS lms_course_retrievals (
    -- 年度ごとの講義一覧の取得履歴。取得ごとに追記し、過去の一覧を保持する
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    academic_year INTEGER NOT NULL CHECK (academic_year BETWEEN 1 AND 9999) -- 対象の学年度（1〜9999）
);
CREATE INDEX IF NOT EXISTS lms_course_retrievals_year ON lms_course_retrievals(academic_year, timestamp_millis, timestamp_counter, id);
CREATE TABLE IF NOT EXISTS lms_courses (
    -- 講義一覧のスナップショット。LMSの講義IDがない行も表示順を含めて保持する
    retrieval_id TEXT NOT NULL REFERENCES lms_course_retrievals(id), -- 講義一覧の取得ID
    position INTEGER NOT NULL, -- 取得した一覧内の表示順（0始まり）
    lms_course_id TEXT, -- LMSの講義ID。IDが取得できない行はNULL
    name TEXT NOT NULL, -- 講義名
    availability TEXT NOT NULL -- LMSに表示された講義の公開・利用状態
        CHECK (
            (availability = 'available' AND lms_course_id IS NOT NULL)
            OR (availability = 'unavailable' AND lms_course_id IS NULL)
        ),
    type TEXT NOT NULL CHECK (type IN ('scheduled', 'other', 'unknown')), -- 時間割区分：scheduled（曜日・時限あり）、other（その他）、unknown（不明）
    weekday INTEGER CHECK (weekday BETWEEN 1 AND 7), -- 曜日（1＝月曜〜7＝日曜）。scheduled以外はNULL
    period INTEGER CHECK (period >= 1), -- 時限（1始まり）。scheduled以外はNULL
    CHECK (
        (type = 'scheduled' AND weekday IS NOT NULL AND period IS NOT NULL)
        OR (type IN ('other', 'unknown') AND weekday IS NULL AND period IS NULL)
    ),
    PRIMARY KEY (retrieval_id, position)
);
CREATE INDEX IF NOT EXISTS lms_courses_course_retrieval ON lms_courses(lms_course_id, retrieval_id);

CREATE TABLE IF NOT EXISTS lms_course_material_retrievals (
    -- 講義ごとの教材一覧の取得履歴。空の一覧を取得した場合も記録する
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    lms_course_id TEXT NOT NULL -- 取得対象のLMS講義ID
);
CREATE INDEX IF NOT EXISTS lms_material_retrievals_course ON lms_course_material_retrievals(lms_course_id, timestamp_millis, timestamp_counter, id);
CREATE TABLE IF NOT EXISTS lms_course_material_folders (
    -- 教材一覧の取得時点における教材フォルダー。LMS上では「授業」と表示されるまとまり
    retrieval_id TEXT NOT NULL REFERENCES lms_course_material_retrievals(id), -- 教材一覧の取得ID
    position INTEGER NOT NULL, -- 取得した一覧内のフォルダー表示順（0始まり）
    name TEXT NOT NULL, -- 教材フォルダー名
    class_date TEXT, -- 授業日（YYYY-MM-DD）。未掲載の場合はNULL
    description_html TEXT, -- フォルダーの説明HTML。取得できない場合はNULL
    PRIMARY KEY (retrieval_id, position)
);
CREATE TABLE IF NOT EXISTS lms_course_materials (
    -- 教材一覧のスナップショット。教材の種類・状態・公開期限と所属フォルダーを保持する
    retrieval_id TEXT NOT NULL, -- 教材一覧の取得ID
    position INTEGER NOT NULL, -- 全フォルダーを通した教材の表示順（0始まり）
    folder_position INTEGER NOT NULL, -- 同じ取得内の所属フォルダーの表示順
    lms_material_id TEXT NOT NULL, -- LMSの教材ID。同じ取得内で一意
    name TEXT NOT NULL, -- 教材名
    type TEXT NOT NULL CHECK (type IN ('material', 'report', 'test', 'questionnaire', 'e-learning', 'board', 'feedback', 'unknown')), -- 教材種別：material、report、test、questionnaire、e-learning、board、feedback、unknown
    status TEXT NOT NULL, -- 教材種別に応じた閲覧・提出・受験等の状態。不明な値はunknown。許容値はCHECK制約で定義
    material_link_available BOOLEAN NOT NULL CHECK (material_link_available IN (0, 1)), -- 教材へのリンクが利用可能か（0＝不可、1＝可）
    publication_deadline_kind TEXT NOT NULL CHECK (publication_deadline_kind IN ('at', 'unlisted', 'closed', 'unknown')), -- 公開期限の区分：at（日時あり）、unlisted（掲載なし）、closed（公開終了）、unknown（不明）
    publication_deadline_at INTEGER, -- 公開期限（Unixミリ秒）。区分がatの場合のみ値を持つ
    resource_availability TEXT CHECK ((type = 'material' AND resource_availability IS NOT NULL AND resource_availability IN ('available', 'unavailable')) OR (type != 'material' AND resource_availability IS NULL)), -- LMSに表示された資料の公開・利用状態
    CHECK ((publication_deadline_kind = 'at') = (publication_deadline_at IS NOT NULL)),
    CHECK (
        status = 'unknown'
        OR (type = 'material' AND status IN ('unviewed', 'viewed', 'partially-viewed'))
        OR (type = 'report' AND status IN ('unviewed', 'unsubmitted', 'submitted', 'resubmission-required', 'evaluated'))
        OR (type IN ('test', 'e-learning') AND status IN ('not-started', 'in-progress', 'completed'))
        OR (type = 'questionnaire' AND status IN ('unanswered', 'answered'))
        OR (type = 'board' AND status IN ('unposted', 'evaluated'))
        OR (type = 'feedback' AND status IN ('unevaluated', 'evaluated'))
    ),
    PRIMARY KEY (retrieval_id, position),
    UNIQUE (retrieval_id, lms_material_id),
    FOREIGN KEY (retrieval_id, folder_position) REFERENCES lms_course_material_folders(retrieval_id, position)
);
CREATE INDEX IF NOT EXISTS lms_materials_material_retrieval ON lms_course_materials(lms_material_id, retrieval_id);

CREATE TABLE IF NOT EXISTS lms_material_resource_retrievals (
    -- 教材ごとの資料一覧の取得履歴。未取得と、取得済みの空一覧を区別する
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    lms_material_id TEXT NOT NULL, -- 取得対象のLMS教材ID
    UNIQUE (id, lms_material_id)
);
CREATE INDEX IF NOT EXISTS lms_resource_retrievals_material ON lms_material_resource_retrievals(lms_material_id, timestamp_millis, timestamp_counter, id);
CREATE TABLE IF NOT EXISTS lms_material_resources (
    -- 資料一覧のスナップショット。ファイルや外部リンクの情報を取得時点のまま保持する
    retrieval_id TEXT NOT NULL REFERENCES lms_material_resource_retrievals(id), -- 資料一覧の取得ID
    position INTEGER NOT NULL, -- 取得した一覧内の表示順（0始まり）
    lms_resource_id TEXT NOT NULL, -- LMSの資料ID。同じ取得内で一意
    name TEXT NOT NULL, -- 資料名
    type TEXT NOT NULL CHECK (type IN ('file', 'external', 'unknown')), -- 資料種別：file（ファイル）、external（外部リンク）、unknown（不明）
    status TEXT NOT NULL CHECK (status IN ('unviewed', 'viewed', 'unknown')), -- 閲覧状態：unviewed（未閲覧）、viewed（閲覧済み）、unknown（不明）
    registered_on TEXT, -- 登録日（YYYY-MM-DD）。未掲載の場合はNULL
    first_viewed_on TEXT, -- 初回閲覧日（YYYY-MM-DD）。未掲載の場合はNULL
    description TEXT, -- 資料の説明。取得できない場合はNULL
    url TEXT CHECK (type != 'external' OR url IS NOT NULL), -- LMSから取得した資料のURL
    PRIMARY KEY (retrieval_id, position),
    UNIQUE (retrieval_id, lms_resource_id)
);
CREATE INDEX IF NOT EXISTS lms_resources_resource_retrieval ON lms_material_resources(lms_resource_id, retrieval_id);
CREATE TABLE IF NOT EXISTS lms_saved_files (
    -- LMSのファイル資料ごとの現在の保存ファイル。成功時だけ置き換え、公開終了後も保持する
    lms_material_id TEXT NOT NULL, -- LMSの教材ID。資料IDと組み合わせて保存ファイルを識別する
    lms_resource_id TEXT NOT NULL, -- LMSの資料ID
    content_hash TEXT NOT NULL, -- 原本のSHA-256。同じ内容を複数資料から参照できる
    original_filename TEXT NOT NULL, -- 保存ファイルの元のファイル名
    original_size INTEGER NOT NULL CHECK (original_size >= 0), -- 保存時の圧縮を行う前の原本サイズ（バイト）
    resource_retrieval_id TEXT NOT NULL, -- 保存ファイルに対応する資料一覧の取得ID。教材ID・資料IDの両方との整合性を外部キーで保証する
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= 0), -- 保存ファイル情報の更新時の論理タイムスタンプのミリ秒部分。取得履歴とは独立
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番
    PRIMARY KEY (lms_material_id, lms_resource_id),
    FOREIGN KEY (resource_retrieval_id, lms_resource_id) REFERENCES lms_material_resources(retrieval_id, lms_resource_id),
    FOREIGN KEY (resource_retrieval_id, lms_material_id) REFERENCES lms_material_resource_retrievals(id, lms_material_id)
);
CREATE INDEX IF NOT EXISTS lms_saved_files_content_hash ON lms_saved_files(content_hash);

CREATE TABLE IF NOT EXISTS google_drive_folders (
    -- Google Driveのフォルダーごとの最終取得情報。取得成功時だけ更新し、一覧の完全性は判定しない
    folder_id TEXT PRIMARY KEY NOT NULL CHECK (length(folder_id) BETWEEN 1 AND 256 AND folder_id NOT GLOB '*[^A-Za-z0-9_-]*'), -- Google DriveのフォルダーID
    retrieval_id TEXT NOT NULL, -- 最後に成功した一覧取得を識別するID（UUID）。取得履歴への参照ではない
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0) -- 最後に取得が成功した時刻（Unixミリ秒）
);
CREATE TABLE IF NOT EXISTS google_drive_folder_entries (
    -- フォルダー直下の項目ごとの最終観測情報。再取得で未観測になっても保持し、古い属性は残さない
    folder_id TEXT NOT NULL REFERENCES google_drive_folders(folder_id), -- 親のGoogle DriveフォルダーID
    entry_id TEXT NOT NULL CHECK (length(entry_id) BETWEEN 1 AND 256 AND entry_id NOT GLOB '*[^A-Za-z0-9_-]*'), -- Google Driveのファイルまたは子フォルダーのID
    retrieval_id TEXT NOT NULL, -- この項目を最後に観測した一覧の取得ID（UUID）
    kind TEXT NOT NULL CHECK (kind IN ('file', 'folder')), -- 項目種別：file（ファイル）、folder（子フォルダー）
    name TEXT NOT NULL, -- 最後に観測した表示名。同名の別項目も許可する
    url TEXT NOT NULL, -- resourcekeyを保持した、最後に観測した項目URL
    PRIMARY KEY (folder_id, entry_id)
);

CREATE TABLE IF NOT EXISTS google_drive_saved_files (
    -- Google Driveのファイルごとの現在の保存ファイル。LMSの取得履歴とは独立して保持する
    file_id TEXT PRIMARY KEY NOT NULL CHECK (length(file_id) BETWEEN 1 AND 256 AND file_id NOT GLOB '*[^A-Za-z0-9_-]*'), -- Google DriveのファイルID。同じファイルへの複数のリンクで保存情報を共有する
    content_hash TEXT NOT NULL, -- 原本のSHA-256
    original_filename TEXT NOT NULL, -- 保存ファイルの元のファイル名
    original_size INTEGER NOT NULL CHECK (original_size >= 0), -- 保存時の圧縮を行う前の原本サイズ（バイト）
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= 0), -- 最後に保存が成功した際の論理タイムスタンプのミリ秒部分
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0) -- 論理タイムスタンプの同一ミリ秒内の連番
);
CREATE INDEX IF NOT EXISTS google_drive_saved_files_content_hash ON google_drive_saved_files(content_hash);

CREATE TABLE IF NOT EXISTS lms_report_details (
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
);
CREATE INDEX IF NOT EXISTS lms_report_details_material ON lms_report_details(lms_material_id, timestamp_millis, timestamp_counter, id);

CREATE TABLE IF NOT EXISTS lms_test_overviews (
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
);
CREATE INDEX IF NOT EXISTS lms_test_overviews_material ON lms_test_overviews(lms_material_id, timestamp_millis, timestamp_counter, id);

CREATE TABLE IF NOT EXISTS lms_questionnaires (
    -- アンケート詳細のスナップショット。設問が0件でも、取得ごとに追記する
    id TEXT PRIMARY KEY NOT NULL, -- 種類ごとに独立した、端末間で一意な取得ID（UUID）
    retrieved_at INTEGER NOT NULL CHECK (retrieved_at >= 0), -- 取得時刻（Unixミリ秒）。表示用の日時
    timestamp_millis INTEGER NOT NULL CHECK (timestamp_millis >= retrieved_at), -- 取得順序を比較する論理タイムスタンプのミリ秒部分。取得日時とは別に保持する
    timestamp_counter INTEGER NOT NULL CHECK (timestamp_counter >= 0), -- 論理タイムスタンプの同一ミリ秒内の連番。同値の場合は取得IDで順序を決める
    lms_material_id TEXT NOT NULL, -- 取得対象のLMS教材ID
    status TEXT NOT NULL CHECK (status IN ('unanswered', 'answered', 'unknown')), -- 取得時の回答状況：unanswered（未回答）、answered（回答済み）、unknown（不明）
    opens_at INTEGER, -- 公開開始時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    closes_at INTEGER, -- 公開終了時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    results_available_at INTEGER, -- 結果公開時刻（Unixミリ秒）。不明・未掲載の場合はNULL
    anonymous BOOLEAN CHECK (anonymous IN (0, 1)), -- 匿名種別（0＝記名、1＝匿名、NULL＝不明）
    correction_mode TEXT NOT NULL CHECK (correction_mode IN ('unknown', 'not-allowed', 'unlimited', 'limited')), -- 回答の訂正条件：unknown（不明）、not-allowed（不可）、unlimited（無制限）、limited（回数制限）
    correction_limit INTEGER CHECK (typeof(correction_limit) = 'integer' AND correction_limit >= 0 OR correction_limit IS NULL), -- 訂正回数の上限（0以上）。correction_modeがlimitedの場合のみ値を持つ
    CHECK (opens_at IS NULL OR closes_at IS NULL OR closes_at >= opens_at),
    CHECK ((correction_mode = 'limited') = (correction_limit IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS lms_questionnaires_material ON lms_questionnaires(lms_material_id, timestamp_millis, timestamp_counter, id);

CREATE TABLE IF NOT EXISTS lms_questionnaire_questions (
    -- アンケートの取得時に表示された設問。回答は保存しない
    retrieval_id TEXT NOT NULL REFERENCES lms_questionnaires(id), -- アンケート詳細の取得ID
    position INTEGER NOT NULL CHECK (typeof(position) = 'integer' AND position >= 0), -- アンケート内の設問の表示順（0始まり）
    prompt TEXT NOT NULL, -- 設問文
    description TEXT, -- 設問の補足説明。不明・未掲載の場合はNULL
    required BOOLEAN NOT NULL CHECK (required IN (0, 1)), -- 回答が必須か（0＝任意、1＝必須）
    kind TEXT NOT NULL CHECK (kind IN ('single-choice', 'multiple-choice', 'free-response', 'unknown')), -- 回答形式：single-choice（単一選択）、multiple-choice（複数選択）、free-response（自由記述）、unknown（不明）
    PRIMARY KEY (retrieval_id, position)
);

CREATE TABLE IF NOT EXISTS lms_questionnaire_question_choices (
    -- アンケートの取得時に表示された、設問ごとの選択肢
    retrieval_id TEXT NOT NULL, -- アンケート詳細の取得ID
    question_position INTEGER NOT NULL, -- アンケート内の親設問の表示順（0始まり）
    position INTEGER NOT NULL CHECK (typeof(position) = 'integer' AND position >= 0), -- 設問内の選択肢の表示順（0始まり）
    label TEXT NOT NULL, -- 選択肢の文言。異なる選択肢に同じ文言が表示される場合も順序どおりに保持する
    PRIMARY KEY (retrieval_id, question_position, position),
    FOREIGN KEY (retrieval_id, question_position) REFERENCES lms_questionnaire_questions(retrieval_id, position)
);
