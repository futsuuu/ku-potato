package tests

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"sync/atomic"
	"testing"
	"time"

	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"

	adapter "github.com/futsuuu/ku-potato/browser-worker/browser"
	"google.golang.org/protobuf/proto"
)

func chrome(t *testing.T) string {
	t.Helper()
	for _, name := range []string{"google-chrome", "chromium", "chromium-browser", "msedge", "chrome"} {
		if path, err := exec.LookPath(name); err == nil {
			return path
		}
	}
	for _, path := range []string{filepath.Join(os.Getenv("LOCALAPPDATA"), "Google", "Chrome", "Application", "chrome.exe"), `C:\Program Files\Google\Chrome\Application\chrome.exe`, `C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`} {
		if _, err := os.Stat(path); err == nil {
			return path
		}
	}
	t.Skip("Chrome unavailable")
	return ""
}

func assertQuestionnaireQuestions(t *testing.T, questions []*workerproto.QuestionnaireQuestion) {
	t.Helper()
	want := []*workerproto.QuestionnaireQuestion{
		{
			Prompt:      "コメント",
			Description: new("理由も 書いてください。"),
			Required:    true,
			Kind:        workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_FREE_RESPONSE,
		},
		{
			Prompt:      "該当するもの",
			Description: new("複数選択可"),
			Kind:        workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_MULTIPLE_CHOICE,
			Choices:     []string{"項目A", "項目B"},
		},
		{
			Prompt:  "どちらを選びますか",
			Kind:    workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_SINGLE_CHOICE,
			Choices: []string{"選択肢1", "選択肢2"},
		},
		{
			Prompt: "回答欄が非表示の設問",
			Kind:   workerproto.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_UNKNOWN,
		},
	}
	if !proto.Equal(
		&workerproto.Questionnaire{Questions: questions},
		&workerproto.Questionnaire{Questions: want},
	) {
		t.Fatalf("questionnaire questions = %v, want %v", questions, want)
	}
}

func TestBrowserAgainstLocalLMS(t *testing.T) {
	executable := chrome(t)
	ssoSystem := httptest.NewServer(
		http.HandlerFunc(
			func(w http.ResponseWriter, r *http.Request) { fmt.Fprint(w, "<p>Authentication required</p>") },
		),
	)
	defer ssoSystem.Close()
	var allowed atomic.Bool
	allowed.Store(true)
	var materialMalformed atomic.Bool
	var materialPrivate atomic.Bool
	var materialRemoved atomic.Bool
	var requireHomeToken atomic.Bool
	var reportPageLoads, materialActions atomic.Int32
	lms := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		switch r.URL.Path {
		case "/lms/homeRedirect/":
			cookie, err := r.Cookie("session")
			if err == nil && cookie.Value == "ok" &&
				(!requireHomeToken.Load() || r.URL.Query().Get("sid") == "fixture") {
				http.Redirect(w, r, "/lms/homeHoml/doIndex", http.StatusFound)
				return
			}
			http.Redirect(w, r, "/lms/error/notLogin", http.StatusFound)
		case "/lms/error/notLogin":
			w.WriteHeader(http.StatusUnauthorized)
			fmt.Fprint(w, "<p>Not logged in</p>")
		case "/lms":
			fmt.Fprint(
				w,
				`<p>統合認証アカウントでログインします</p><form action="/login"><button name="loginButton">Login</button></form>`,
			)
		case "/login":
			if allowed.Load() {
				http.SetCookie(
					w,
					&http.Cookie{Name: "session", Value: "ok", Path: "/", MaxAge: 3600},
				)
				http.Redirect(w, r, "/lms/homeHoml/doIndex", http.StatusFound)
			} else {
				http.Redirect(w, r, ssoSystem.URL+"/pub/login.cgi", http.StatusFound)
			}
		case "/lms/homeHoml/doIndex":
			fmt.Fprint(w, `<a href="/lms/homeRedirect/?sid=fixture">HOME</a>`)
			fmt.Fprint(
				w,
				`<span class="lms-search-condition-title">講義一覧</span><select name="nendo"><option value="2026" selected>2026</option></select><div class="lms-weekly-area"><div class="lms-daybox"><div class="lms-category-title">月曜日</div><div class="lms-flex-container"><div class="lms-card"><div class="courseCardInfo">2限<span class="term">1Q～3Q</span></div><div class="lms-cardcontents"><div class="lms-cardname"><a onclick="formSubmit('KOG1')" href="/lms/homeHoml/doLinkKougi">Course</a></div></div></div>`,
			)
			w.(http.Flusher).Flush()
			select {
			case <-time.After(300 * time.Millisecond):
			case <-r.Context().Done():
				return
			}
			fmt.Fprint(
				w,
				`<div class="lms-card"><div class="courseCardInfo">3限<span class="term">前期</span></div><div class="lms-cardcontents"><div class="lms-cardname">Unavailable course</div></div></div></div></div>
<div class="lms-daybox"><div class="lms-category-title">その他</div><div class="lms-flex-container"><div class="lms-card"><div class="courseCardInfo"><span class="term">その他</span></div><div class="lms-cardcontents"><div class="lms-cardname"><a onclick="formSubmit('KOG2')" href="/lms/homeHoml/doLinkKougi">Other course</a></div></div></div></div></div>
<div class="lms-daybox"><div class="lms-category-title">金曜日</div><div class="lms-flex-container"><div class="lms-card"><div class="courseCardInfo">6限<span class="term">後期</span></div><div class="lms-cardcontents"><div class="lms-cardname"><a onclick="formSubmit('KOG1')" href="/lms/homeHoml/doLinkKougi">Course</a></div></div></div></div></div>
</div><script>function formSubmit(){}</script>`,
			)
		case "/lms/homeHoml/doLinkKougi":
			requireHomeToken.Store(true)
			// Navigation exposes the new URL before the document body is parsed.
			fmt.Fprint(w, "<!doctype html><html><head><meta charset='utf-8'>")
			w.(http.Flusher).Flush()
			select {
			case <-time.After(300 * time.Millisecond):
			case <-r.Context().Done():
				return
			}
			fmt.Fprint(w, "</head><body>")
			fmt.Fprint(w, `<a href="/lms/homeRedirect/?sid=fixture">HOME</a>`)
			if materialMalformed.Load() {
				fmt.Fprint(w, "<p>Unexpected page</p>")
				return
			}
			fmt.Fprint(
				w,
				`<table><tr><th>授業実施日</th></tr><tr class="accordionHeader"><td class="courseFolderName">Week 1</td><td class="checkStBoldJyugyoDy">2026/10/05</td></tr>`,
			)
			w.(http.Flusher).Flush()
			select {
			case <-time.After(300 * time.Millisecond):
			case <-r.Context().Done():
				return
			}
			fmt.Fprint(
				w,
				`<tr><td><div><input type="hidden" name="folder"><p>今週の教材<br>予習してください。</p><table>`,
			)
			if !materialRemoved.Load() {
				if materialPrivate.Load() {
					fmt.Fprint(
						w,
						`<tr><td class="kyozaititleCell" id="SRY1"><i title="資料"></i>Handout</td><td>公開終了</td></tr>`,
					)
				} else {
					fmt.Fprint(
						w,
						`<tr><td class="kyozaititleCell" id="SRY1"><i title="資料"></i><a href="/lms/corsColl/doLinkKyozaiTitle">Handout</a></td><td>2026/10/31 24:00</td></tr>`,
					)
				}
			}
			reportStatus := "未参照"
			if reportPageLoads.Load() > 0 {
				reportStatus = "未提出"
			}
			fmt.Fprintf(
				w,
				`<tr><td class="hide" hidden>02</td><td class="kyozaititleCell" id="REP1"><i title="レポート"></i><a href="/lms/corsColl/doLinkKyozaiTitle?id=REP1">Report</a></td><td>2026/10/31 24:00</td><td><span>%s</span></td></tr>
<tr><td class="hide" hidden>03</td><td class="kyozaititleCell" id="TES1"><i title="テスト"></i><a href="/lms/corsColl/doLinkKyozaiTitle?id=TES1">Test</a></td><td>－</td><td>未実施</td></tr>
<tr><td class="kyozaititleCell" id="REP2"><i title="レポート"></i>Private report</td><td>公開終了</td><td>提出済</td></tr>
<tr><td class="hide" hidden>04</td><td class="kyozaititleCell" id="ANK1"><i title="アンケート"></i><a href="/lms/corsColl/doLinkKyozaiTitle?id=ANK1">Questionnaire</a></td><td>－</td><td>回答済</td></tr>
<tr><td class="kyozaititleCell" id="ANK2"><i title="アンケート"></i>Private questionnaire</td><td>公開終了</td><td>未回答</td></tr>
</table></div></td></tr></table>`,
				reportStatus,
			)
		case "/lms/materialAction":
			materialActions.Add(1)
			http.Error(w, "material must not be started or submitted", http.StatusForbidden)
		case "/lms/corsColl/doLinkKyozaiTitle":
			fmt.Fprint(w, `<a href="/lms/homeRedirect/?sid=fixture">HOME</a>`)
			switch r.URL.Query().Get("id") {
			case "REP1":
				reportPageLoads.Add(1)
				fmt.Fprint(w, `<script>window.Map = function Map() {};</script>
<table class="lms-form-table">
<tr><th>提出期間</th><td>2026/10/01 (木) 15:00 から<span>2026/10/31 (土) 24:00 まで</span></td></tr>
<tr><th>状況</th><td><span>未提出</span></td><th>提出後の訂正</th><td>可(回数制限なし)</td></tr>
</table>
<div id="HTMLEditor_subject"><p>課題文<br>詳細を記入してください。</p></div>
<form action="/lms/materialAction" method="post">
<div id="text_input" hidden><textarea name="answer"></textarea></div>
<div id="file_input"><p class="cs_bottom5">※ファイル容量は合計で5MBまでに制限されています。</p><input type="file" hidden><button type="button">ファイルを選択</button></div>
<button type="submit">提出</button>
</form>`)
				return
			case "TES1":
				fmt.Fprint(w, `<div id="cs_centerinVox"><table class="lms-form-table">
<tr><th>問題数</th><td>3</td><th>満点</th><td>15.5点</td><th>制限時間</th><td>30分</td></tr>
<tr><th>状況</th><td>未実施</td><th>実施回数</th><td>1回目</td><th>実施可能回数</th><td>残り4回</td></tr>
<tr><th>公開期間</th><td>2026/10/05 (月) 14:40 から 2026/10/08 (木) 23:59 まで</td></tr>
<tr><th>テスト提出期限</th><td>2026/10/08 (木) 24:00 まで</td></tr>
<tr><th>結果公開日時</th><td>2026/10/10 (土) 09:00</td></tr>
</table>
<div class="lms-category-title"><h3>注意事項</h3></div>
<p class="box01">時間内に提出してください。<br>提出後は閉じてください。</p>
<p class="box05">別の案内</p>
</div>
<form action="/lms/materialAction" method="post"><button type="submit">テスト開始</button></form>`)
				return
			case "ANK1":
				fmt.Fprint(w, `<table class="lms-form-table">
<tr><th>公開期間</th><td>2026/10/01 (木) 09:00 から2026/10/15 (木) 24:00 まで</td></tr>
<tr><th>匿名種別</th><td>記名</td></tr>
<tr><th>結果の公開日時</th><td>2026/10/20 (火) 12:00</td></tr>
<tr><th>提出後の訂正</th><td>訂正1回目(回数制限なし)</td></tr>
</table>
<form id="prvrForm" action="/lms/materialAction" method="post">
<div id="lms-centerinVox">
<div class="lms-category-title">
<h3>コメント<span class="lms-required">入力必須</span></h3>
<p class="box02">理由も<br>書いてください。</p>
<table class="lms-form-table"><tr><td><textarea name="answer">A private answer</textarea></td></tr></table>
</div>
<div class="lms-category-title">
<h3>該当するもの</h3>
<p class="box02">複数選択可<br>
<nobr><span class="lms-checkbox"><input type="checkbox" checked value="student-selection"></span>項目A</nobr><br>
<nobr><span class="lms-checkbox"><input type="checkbox"></span>項目B</nobr>
</p>
</div>
<div class="lms-category-title">
<h3>どちらを選びますか</h3>
<p class="box02"><input type="radio" id="option1" name="option"><label for="option1">選択肢1</label>
<input type="radio" id="option2" name="option" checked><label for="option2">選択肢2</label></p>
</div>
<div class="lms-category-title">
<h3>回答欄が非表示の設問</h3><p class="box02">A previously submitted answer</p>
</div>
</div>
<button type="submit">提出</button>
</form>`)
				return
			}
			fmt.Fprint(
				w,
				`<table><tr><th>資料名</th></tr><tr><td data-label="資料名"><i title="ファイル資料"></i><a href="javascript:downloadFile('FIL1','SRS1')">handout.txt</a></td></tr><tr><td data-label="資料名"><i title="外部資料"></i><a href="/external?syosaiId=SRS2&amp;fileurl=https%3A%2F%2Fexample.org%2Fresource%23anchor">External</a></td></tr></table><script>function downloadFile(){location.href='/file'}</script>`,
			)
		case "/file":
			w.Header().Set("Content-Type", "application/octet-stream")
			w.Header().Set("Content-Disposition", `attachment; filename="handout.txt"`)
			fmt.Fprint(w, "fixture file")
		default:
			http.NotFound(w, r)
		}
	}))
	defer lms.Close()
	data := t.TempDir()
	downloadDir := filepath.Join(t.TempDir(), "downloads")
	browser, err := adapter.New(
		adapter.Options{
			StateDir:    data,
			CacheDir:    filepath.Join(t.TempDir(), "cache"),
			DownloadDir: downloadDir,
			Executable:  executable,
			LMSURL:      lms.URL,
			SSOURL:      ssoSystem.URL,
			Parallelism: 1,
		},
	)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = browser.Close() })
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Minute)
	defer cancel()
	courses, err := browser.Courses(ctx)
	allowed.Store(false)
	if err != nil || len(courses.Courses) != 4 ||
		courses.Courses[0].GetAvailable().GetValue() != "KOG1" {
		t.Fatal("persistent authentication", courses, err)
	}
	for i, want := range []struct {
		kind            string
		weekday, period int64
	}{{"scheduled", 1, 2}, {"scheduled", 1, 3}, {"other", 0, 0}, {"scheduled", 5, 6}} {
		course := courses.Courses[i]
		if courses.AcademicYear != 2026 {
			t.Fatalf("course %d: incorrect year: %+v", i, course)
		}
		if want.kind == "other" {
			if course.GetOther() == nil || course.GetScheduled() != nil {
				t.Fatal("other course retained a schedule", course)
			}
		} else if course.GetScheduled() == nil || int64(course.GetScheduled().GetWeekday()) != want.weekday || int64(course.GetScheduled().GetPeriod()) != want.period {
			t.Fatalf("course %d: incorrect schedule: %+v", i, course)
		}
	}
	if courses.Courses[1].GetUnavailable() == nil ||
		courses.Courses[3].GetAvailable().GetValue() != "KOG1" {
		t.Fatal("unavailable or duplicate course placement was lost", courses)
	}
	materials, err := browser.Materials(ctx, "KOG1")
	if err != nil {
		t.Fatal("materials", err)
	}
	if len(materials.GetCourseMaterials().GetFolders()) != 1 ||
		materials.GetCourseMaterials().GetFolders()[0].GetMaterials()[0].GetPublicationDeadline().
			GetAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-31T15:00:00Z" {
		t.Fatal(materials)
	}
	if got := materials.GetCourseMaterials().GetFolders()[0].DescriptionHtml; got == nil ||
		*got != "<p>今週の教材<br>予習してください。</p>" {
		t.Fatalf("folder description = %v", got)
	}
	items := materials.GetCourseMaterials().GetFolders()[0].GetMaterials()
	if items[1].GetReport().
		GetStatus() !=
		workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNVIEWED ||
		items[2].GetTest().GetStatus() != workerproto.TestStatus_TEST_STATUS_NOT_STARTED {
		t.Fatal("report or test status missing from the material listing", items)
	}
	report, err := browser.MaterialContents(ctx, "REP1", "KOG1")
	if err != nil {
		t.Fatal("report", err)
	}
	currentReport := report.GetCourseMaterials().GetFolders()[0].GetMaterials()[1].GetReport()
	if currentReport.GetStatus() != workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNSUBMITTED {
		t.Fatal("report listing still shows the pre-navigation status", currentReport)
	}
	detail := report.GetReport()
	if detail.GetPromptHtml() != "<p>課題文<br>詳細を記入してください。</p>" ||
		detail.GetStatus() != workerproto.ReportStatus_REPORT_STATUS_UNSUBMITTED ||
		detail.GetSubmissionPeriod().
			GetAt().
			GetDueAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-31T15:00:00Z" ||
		detail.GetSubmissionPeriod().
			GetAt().
			GetStartsAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-01T06:00:00Z" ||
		detail.GetCorrectionPolicy().GetUnlimited() == nil ||
		detail.TextAnswerAllowed == nil || detail.GetTextAnswerAllowed() || !detail.GetFileAnswerAllowed() ||
		detail.GetMaxTotalFileBytes() != 5<<20 ||
		report.GetResourceList() != nil || report.GetTestOverview() != nil {
		t.Fatal("incorrect report details", detail)
	}
	test, err := browser.MaterialContents(ctx, "TES1", "KOG1")
	if err != nil {
		t.Fatal("test", err)
	}
	overview := test.GetTestOverview()
	if overview == nil || overview.GetStatus() != workerproto.TestStatus_TEST_STATUS_NOT_STARTED ||
		overview.GetQuestionCount() != 3 || overview.GetMaximumScore() != 15.5 ||
		overview.GetTimeLimitMinutes() != 30 || overview.GetAttemptNumber() != 1 ||
		overview.GetRemainingAttempts() != 4 ||
		overview.GetPrecautions() != "時間内に提出してください。\n提出後は閉じてください。" ||
		overview.GetOpensAt().AsTime().Format(time.RFC3339) != "2026-10-05T05:40:00Z" ||
		overview.GetClosesAt().AsTime().Format(time.RFC3339) != "2026-10-08T14:59:00Z" ||
		overview.GetSubmissionDueAt().AsTime().Format(time.RFC3339) != "2026-10-08T15:00:00Z" ||
		overview.GetResultsAvailableAt().AsTime().Format(time.RFC3339) != "2026-10-10T00:00:00Z" ||
		test.GetResourceList() != nil || test.GetReport() != nil {
		t.Fatal("incorrect test overview", overview)
	}
	var unanswered *workerproto.QuestionnaireMaterial
	for _, item := range items {
		if item.GetId().GetValue() == "ANK2" {
			unanswered = item.GetQuestionnaire()
			break
		}
	}
	if unanswered.GetStatus() != workerproto.QuestionnaireStatus_QUESTIONNAIRE_STATUS_UNANSWERED {
		t.Fatal("unanswered questionnaire status not extracted", unanswered)
	}
	questionnaireSnapshot, err := browser.MaterialContents(ctx, "ANK1", "KOG2")
	if err != nil {
		t.Fatal("questionnaire", err)
	}
	if got := questionnaireSnapshot.GetCourseMaterials().GetCourseId().GetValue(); got != "KOG2" {
		t.Fatalf("questionnaire found in course %q instead of the preferred course", got)
	}
	questionnaire := questionnaireSnapshot.GetQuestionnaire()
	if questionnaire == nil ||
		questionnaire.GetStatus() != workerproto.QuestionnaireStatus_QUESTIONNAIRE_STATUS_ANSWERED ||
		questionnaire.Anonymous == nil || questionnaire.GetAnonymous() ||
		questionnaire.GetOpensAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-01T00:00:00Z" ||
		questionnaire.GetClosesAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-15T15:00:00Z" ||
		questionnaire.GetResultsAvailableAt().
			AsTime().
			Format(time.RFC3339) !=
			"2026-10-20T03:00:00Z" ||
		questionnaire.GetCorrectionPolicy().GetUnlimited() == nil ||
		questionnaireSnapshot.GetResourceList() != nil || questionnaireSnapshot.GetReport() != nil || questionnaireSnapshot.GetTestOverview() != nil {
		t.Fatal("incorrect questionnaire", questionnaire)
	}
	assertQuestionnaireQuestions(t, questionnaire.GetQuestions())
	privateQuestionnaire, err := browser.MaterialContents(ctx, "ANK2", "KOG1")
	if err != nil || privateQuestionnaire.GetQuestionnaire() != nil ||
		privateQuestionnaire.GetCourseMaterials() == nil {
		t.Fatal(
			"inaccessible questionnaire lost its listing or gained a detail",
			privateQuestionnaire,
			err,
		)
	}
	privateReport, err := browser.MaterialContents(ctx, "REP2", "KOG1")
	if err != nil || privateReport.GetReport() != nil || privateReport.GetCourseMaterials() == nil {
		t.Fatal("inaccessible report lost its listing or gained a detail", privateReport, err)
	}
	resources, err := browser.MaterialContents(ctx, "SRY1", "KOG1")
	if err != nil || len(resources.GetResourceList().GetResources()) != 2 ||
		resources.GetResourceList().GetResources()[0].GetId().GetValue() != "SRS1" {
		t.Fatal("resources", resources, err)
	}
	download, err := browser.Download(ctx, "SRY1", "SRS1", "KOG1")
	if err != nil {
		t.Fatal("download", err)
	}
	if filepath.Dir(download.Path) != downloadDir {
		t.Fatalf("download stored outside configured temporary directory: %s", download.Path)
	}
	body, err := os.ReadFile(download.Path)
	if err != nil || string(body) != "fixture file" || download.Filename != "handout.txt" {
		t.Fatal(string(body), download, err)
	}
	_ = os.Remove(download.Path)
	external, err := browser.Download(ctx, "SRY1", "SRS2", "KOG1")
	if err != nil || external.URL != "https://example.org/resource#anchor" {
		t.Fatal(external, err)
	}
	materialPrivate.Store(true)
	private, err := browser.MaterialContents(ctx, "SRY1", "KOG1")
	if err != nil || private.GetResourceList() != nil || private.GetCourseMaterials() == nil ||
		private.GetCourseMaterials().GetFolders()[0].GetMaterials()[0].GetDocument().
			GetResourceAvailability() !=
			workerproto.LinkAvailability_LINK_AVAILABILITY_UNAVAILABLE {
		t.Fatal("private material must not become a fetched empty list", private, err)
	}
	materialRemoved.Store(true)
	removed, err := browser.MaterialContents(ctx, "SRY1", "KOG1")
	if err != nil || removed.GetResourceList() != nil || removed.GetCourseMaterials() == nil ||
		len(removed.GetCourseMaterials().GetFolders()[0].GetMaterials()) != 5 {
		t.Fatal("removed material must keep the latest listing observation", removed, err)
	}
	materialMalformed.Store(true)
	short, stop := context.WithTimeout(ctx, 3*time.Second)
	_, err = browser.Materials(short, "KOG1")
	stop()
	if err == nil {
		t.Fatal("accepted malformed page as empty")
	}
	materialMalformed.Store(false)
	allowed.Store(true)
	_, err = browser.Materials(ctx, "missing-course")
	failure, ok := errors.AsType[*adapter.Failure](err)
	if !ok || failure.Reason != workerproto.FailureReason_FAILURE_REASON_COURSE_NOT_FOUND ||
		(*workerproto.Failure)(failure).GetCourseId().GetValue() != "missing-course" {
		t.Fatalf("missing course lost its ID: %v", err)
	}
	_, err = browser.MaterialContents(ctx, "SRY2", "")
	failure, ok = errors.AsType[*adapter.Failure](err)
	if !ok || failure.Reason != workerproto.FailureReason_FAILURE_REASON_MATERIAL_NOT_FOUND ||
		(*workerproto.Failure)(failure).GetMaterialId().GetValue() != "SRY2" {
		t.Fatalf("missing material lost its ID: %v", err)
	}
	_, err = browser.Download(ctx, "SRY1", "SRS3", "KOG1")
	failure, ok = errors.AsType[*adapter.Failure](err)
	if !ok || failure.Reason != workerproto.FailureReason_FAILURE_REASON_RESOURCE_NOT_FOUND ||
		(*workerproto.Failure)(failure).GetResourceId().GetValue() != "SRS3" {
		t.Fatalf("missing resource lost its ID: %v", err)
	}
	reportPageLoadsBeforeDownload := reportPageLoads.Load()
	_, err = browser.Download(ctx, "REP1", "SRS1", "KOG1")
	if failure, ok := errors.AsType[*adapter.Failure](err); !ok ||
		failure.Reason != workerproto.FailureReason_FAILURE_REASON_RESOURCE_NOT_FOUND ||
		reportPageLoads.Load() != reportPageLoadsBeforeDownload {
		t.Fatalf("requesting a report download must not open the report page: %v", err)
	}
	if materialActions.Load() != 0 {
		t.Fatal("reading material details triggered a submission or attempt")
	}
}
