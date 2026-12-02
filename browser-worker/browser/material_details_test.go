package browser

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/chromedp/cdproto/runtime"
	cd "github.com/chromedp/chromedp"
	workerproto "github.com/futsuuu/ku-potato/browser-worker/protocol"
	"github.com/futsuuu/ku-potato/internal/processlifetime"
	"go.opentelemetry.io/otel"
	"go.opentelemetry.io/otel/attribute"
	"go.opentelemetry.io/otel/codes"
	sdktrace "go.opentelemetry.io/otel/sdk/trace"
	"go.opentelemetry.io/otel/sdk/trace/tracetest"
)

func TestMaterialPageDistinguishesScriptExceptionFromMissingMarker(t *testing.T) {
	executable := testChrome(t)
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		if r.URL.Path == "/" {
			fmt.Fprint(
				w,
				`<table><tr><td class="kyozaititleCell" id="REP1"><a href="/lms/corsColl/doLinkKyozaiTitle?session=private-session">Report</a></td></tr></table>`,
			)
			return
		}
		// Throw only in a later polling iteration, once the marker has appeared.
		fmt.Fprint(
			w,
			`<body><script>setTimeout(() => document.body.id = 'marker', 250)</script></body>`,
		)
	}))
	defer server.Close()
	b, err := New(Options{
		StateDir: t.TempDir(), CacheDir: t.TempDir(), DownloadDir: t.TempDir(),
		Executable: executable, LMSURL: server.URL,
	})
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = b.Close() }()
	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	if err := b.start(ctx); err != nil {
		t.Fatal(err)
	}
	previous := otel.GetTracerProvider()
	recorder := tracetest.NewSpanRecorder()
	provider := sdktrace.NewTracerProvider(sdktrace.WithSpanProcessor(recorder))
	otel.SetTracerProvider(provider)
	defer func() {
		otel.SetTracerProvider(previous)
		_ = provider.Shutdown(context.Background())
	}()
	for _, tc := range []struct {
		name, predicate, status string
		deadline                time.Duration
	}{
		{"script exception", `document.body.id === 'marker' && (() => { throw new TypeError('private report text'); })()`, "javascript-exception", 5 * time.Second},
		{"missing marker", "false", "deadline-exceeded", 2 * time.Second},
	} {
		t.Run(tc.name, func(t *testing.T) {
			tab, stop := operationContext(b.root, ctx)
			defer stop()
			if err := cd.Run(tab, cd.Navigate(server.URL)); err != nil {
				t.Fatal(err)
			}
			request, cancelRequest := context.WithTimeout(ctx, tc.deadline)
			defer cancelRequest()
			tab, stopRequest := operationContext(b.root, request)
			defer stopRequest()
			recorder.Reset()
			err := b.withMaterialPage(
				tab,
				"REP1",
				"report",
				"提出期間",
				tc.predicate,
				func(context.Context) error {
					t.Fatal("attempted extraction before the page was ready")
					return nil
				},
			)
			if tc.status == "javascript-exception" {
				if _, ok := errors.AsType[*runtime.ExceptionDetails](err); !ok {
					t.Fatalf("want JavaScript exception, got %v", err)
				}
			} else if !errors.Is(err, context.Canceled) || !errors.Is(context.Cause(tab), context.DeadlineExceeded) {
				t.Fatalf("want request deadline, got %v (cause %v)", err, context.Cause(tab))
			}
			spans := recorder.Ended()
			if len(spans) != 1 || spans[0].Name() != "browser.material.detail" {
				t.Fatal("missing detail span")
			}
			span := spans[0]
			if span.Status().Code != codes.Error || span.Status().Description != tc.status {
				t.Fatalf("detail status = %+v, want %s", span.Status(), tc.status)
			}
			attributes := attribute.NewSet(span.Attributes()...)
			if stage, _ := attributes.Value("lms.material.stage"); stage.AsString() != "wait-page" {
				t.Fatalf("stage = %s, want wait-page", stage.AsString())
			}
			if tc.status == "deadline-exceeded" {
				state, _ := attributes.Value("lms.material.page_state")
				if state.AsString() != "marker-missing" {
					t.Fatalf("page state = %s, want marker-missing", state.AsString())
				}
			} else {
				events := span.Events()
				if len(events) == 0 {
					t.Fatal("no events recorded in the detail span")
				}
				last := events[len(events)-1]
				fields := attribute.NewSet(last.Attributes...)
				class, _ := fields.Value("exception.type")
				if last.Name != "exception" || class.AsString() != "TypeError" {
					t.Fatalf("missing TypeError event: %v", events)
				}
			}
			fields := fmt.Sprint(span.Attributes(), span.Events(), span.Status())
			if strings.Contains(fields, "private") {
				t.Fatal("detail telemetry contains a private fixture value")
			}
		})
	}
}

func TestDocumentResourcesDoNotWaitForImages(t *testing.T) {
	executable := testChrome(t)
	imageRequested := make(chan struct{}, 1)
	releaseImage := make(chan struct{})
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		switch r.URL.Path {
		case "/":
			fmt.Fprint(
				w,
				`<table><tr><td class="kyozaititleCell" id="SRY1"><a href="/lms/corsColl/doLinkKyozaiTitle">Open</a></td></tr></table>`,
			)
		case "/lms/corsColl/doLinkKyozaiTitle":
			fmt.Fprint(w, `<table><tr><th>資料名</th></tr>
				<tr><td data-label="資料名"><a href="?syosaiId=SRS1&amp;fileurl=https://example.org">Guide</a><img src="/image" alt="外部資料"></td></tr>
				</table>`)
		case "/image":
			select {
			case imageRequested <- struct{}{}:
			default:
			}
			select {
			case <-releaseImage:
			case <-r.Context().Done():
			}
		default:
			http.NotFound(w, r)
		}
	}))
	defer server.Close()
	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	options := append(cd.DefaultExecAllocatorOptions[:],
		cd.ExecPath(executable),
		cd.Flag("edge-skip-compat-layer-relaunch", true),
	)
	allocator, stop := cd.NewExecAllocator(ctx, options...)
	defer stop()
	tab, cancelTab := cd.NewContext(allocator)
	defer cancelTab()
	b := &Browser{opts: Options{LMSURL: server.URL}}
	if err := cd.Run(tab, cd.Navigate(server.URL)); err != nil {
		t.Fatal(err)
	}
	closeProcess, err := processlifetime.BindToParent(cd.FromContext(tab).Browser.Process())
	if err != nil {
		t.Fatal(err)
	}
	defer closeProcess()
	defer close(releaseImage)
	request, cancelRequest := context.WithTimeout(tab, 5*time.Second)
	defer cancelRequest()
	material, err := material(
		rawMaterial{ID: "SRY1", Type: "資料", Linked: true},
		"material",
		"no-deadline",
	)
	if err != nil {
		t.Fatal(err)
	}
	resources, err := b.readDocumentResources(request, material)
	if err != nil || len(resources.GetResources()) != 1 ||
		resources.GetResources()[0].GetId().GetValue() != "SRS1" {
		t.Fatalf("resources = %v, error = %v", resources, err)
	}
	select {
	case <-imageRequested:
	case <-request.Done():
		t.Fatal("browser did not request the slow image")
	}
	var state string
	if err := cd.Run(
		request,
		cd.Evaluate("document.readyState", &state),
	); err != nil ||
		state != "interactive" {
		t.Fatalf("readyState = %q, error = %v", state, err)
	}
}

func TestMaterialTimestampUsesJSTAtSecondPrecision(t *testing.T) {
	want := time.Date(2026, 10, 31, 15, 0, 0, 0, time.UTC)
	for _, value := range []string{"2026/10/31 (土) 24:00", "2026/11/01（日）00:00:00.123"} {
		if got := parseMaterialTimestamp(value); got == nil || !got.AsTime().Equal(want) {
			t.Fatalf("timestamp for %q = %v, want %s", value, got, want)
		}
	}
	for _, value := range []string{"－", "0001/01/01 08:59"} {
		if got := parseMaterialTimestamp(value); got != nil {
			t.Fatalf("timestamp for %q = %v, want absent", value, got)
		}
	}
}

func TestReportKeepsUnlistedAndUnrecognizedDetailsDistinct(t *testing.T) {
	for _, tc := range []struct {
		name     string
		period   *string
		unlisted bool
	}{
		{"unlisted", new("－"), true},
		{"empty", new(""), true},
		{"missing", nil, false},
		{"invalid", new("2026/02/30 (月) 24:00 から"), false},
		{"reversed", new("2026/03/01 01:00 から2026/03/01 00:00 まで"), false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			listing := workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_SUBMITTED
			report := parseReport(reportPage{SubmissionPeriod: tc.period}, listing)
			if (report.GetSubmissionPeriod().GetUnlisted() != nil) != tc.unlisted ||
				(report.GetSubmissionPeriod().GetUnknown() != nil) == tc.unlisted {
				t.Fatal(report.GetSubmissionPeriod())
			}
			if report.GetStatus() != workerproto.ReportStatus_REPORT_STATUS_SUBMITTED ||
				report.GetCorrectionPolicy().GetUnknown() == nil ||
				report.TextAnswerAllowed != nil || report.FileAnswerAllowed != nil ||
				report.MaxTotalFileBytes != nil {
				t.Fatal(report)
			}
		})
	}
}

func TestReportRecognizesUngradedSubmission(t *testing.T) {
	report := parseReport(
		reportPage{Status: "未評価"},
		workerproto.ReportMaterialStatus_REPORT_MATERIAL_STATUS_UNKNOWN,
	)
	if report.GetStatus() != workerproto.ReportStatus_REPORT_STATUS_SUBMITTED {
		t.Fatal(report)
	}
}

func TestCorrectionPolicy(t *testing.T) {
	if got := parseCorrectionPolicy("不可"); got.GetNotAllowed() == nil {
		t.Fatal(got)
	}
	if got := parseCorrectionPolicy("可(2回まで)"); got.GetLimited() != 2 {
		t.Fatal(got)
	}
}

func TestTestOverviewKeepsMissingFieldsAbsent(t *testing.T) {
	overview := parseTestOverview(testOverviewPage{
		Status:             "実施済",
		QuestionCount:      "1",
		MaximumScore:       "-1点",
		TimeLimitMinutes:   "-",
		ResultsAvailableAt: "-",
	}, workerproto.TestStatus_TEST_STATUS_IN_PROGRESS)
	if overview.GetStatus() != workerproto.TestStatus_TEST_STATUS_COMPLETED ||
		overview.GetQuestionCount() != 1 || overview.MaximumScore != nil ||
		overview.TimeLimitMinutes != nil || overview.AttemptNumber != nil ||
		overview.RemainingAttempts != nil || overview.Precautions != nil ||
		overview.GetOpensAt() != nil || overview.GetClosesAt() != nil ||
		overview.GetResultsAvailableAt() != nil || overview.GetSubmissionDueAt() != nil {
		t.Fatal(overview)
	}
}

func TestTestOverviewReadsAttemptNumberAndRemainingAttempts(t *testing.T) {
	overview := parseTestOverview(testOverviewPage{
		AttemptNumber:     "3回目",
		RemainingAttempts: "残り0回",
	}, workerproto.TestStatus_TEST_STATUS_IN_PROGRESS)
	if overview.GetAttemptNumber() != 3 ||
		overview.RemainingAttempts == nil || overview.GetRemainingAttempts() != 0 {
		t.Fatal(overview)
	}
	for _, value := range []string{"残り－回", "4回", "残り4"} {
		malformed := parseTestOverview(testOverviewPage{
			AttemptNumber:     "3回まで",
			RemainingAttempts: value,
		}, workerproto.TestStatus_TEST_STATUS_NOT_STARTED)
		if malformed.AttemptNumber != nil || malformed.RemainingAttempts != nil {
			t.Fatal(malformed)
		}
	}
}

func TestQuestionnaireKeepsMissingMetadataAbsent(t *testing.T) {
	status := workerproto.QuestionnaireStatus_QUESTIONNAIRE_STATUS_UNANSWERED
	questionnaire := parseQuestionnaire(questionnairePage{
		PublicationPeriod:  "-",
		ResultsAvailableAt: "-",
	}, status)
	if questionnaire.GetStatus() != status || questionnaire.GetOpensAt() != nil ||
		questionnaire.GetClosesAt() != nil ||
		questionnaire.GetResultsAvailableAt() != nil ||
		questionnaire.Anonymous != nil ||
		questionnaire.GetCorrectionPolicy().GetUnknown() == nil {
		t.Fatal(questionnaire)
	}
	if anonymous := parseQuestionnaire(
		questionnairePage{Anonymity: "匿名"},
		status,
	); !anonymous.GetAnonymous() {
		t.Fatal(anonymous)
	}
}
