package browserworker

import (
	"context"
	"errors"
	"io"
	"net"
	"os"
	"path/filepath"
	"sync"
	"testing"
	"time"

	"github.com/futsuuu/ku-potato/browser-worker/browser"
	"github.com/futsuuu/ku-potato/browser-worker/protocol"
	"github.com/futsuuu/ku-potato/internal/browsercookie"
	"google.golang.org/grpc"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/credentials/insecure"
	"google.golang.org/grpc/status"
	"google.golang.org/grpc/test/bufconn"
	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/types/known/emptypb"
	"google.golang.org/protobuf/types/known/timestamppb"
)

type fakeSource struct {
	mu     sync.Mutex
	calls  int
	path   string
	fail   error
	result *browser.DownloadResult
}

func (s *fakeSource) Courses(context.Context) (*protocol.CoursesResponse, error) {
	s.mu.Lock()
	s.calls++
	s.mu.Unlock()
	return &protocol.CoursesResponse{
		AcademicYear: 2026,
		Courses: []*protocol.Course{
			{
				Name: "course",
				Access: &protocol.Course_Available{
					Available: &protocol.CourseId{Value: "KOG1"},
				},
				Schedule: &protocol.Course_UnknownSchedule{UnknownSchedule: &emptypb.Empty{}},
			},
		},
	}, nil
}

func (*fakeSource) Materials(_ context.Context, course string) (*protocol.Snapshot, error) {
	return &protocol.Snapshot{
		CourseMaterials: &protocol.CourseMaterials{
			CourseId: &protocol.CourseId{Value: course},
		},
	}, nil
}

func (*fakeSource) MaterialContents(
	_ context.Context,
	material, _ string,
) (*protocol.Snapshot, error) {
	snapshot := &protocol.Snapshot{MaterialId: &protocol.MaterialId{Value: material}}
	switch material {
	case "TES1":
		snapshot.Detail = &protocol.Snapshot_TestOverview{
			TestOverview: &protocol.TestOverview{
				Status:            protocol.TestStatus_TEST_STATUS_NOT_STARTED,
				QuestionCount:     new(uint32(3)),
				AttemptNumber:     new(uint32(1)),
				RemainingAttempts: new(uint32(0)),
				Precautions:       new("Submit within the time limit."),
				SubmissionDueAt:   &timestamppb.Timestamp{Seconds: 42},
			},
		}
	case "ANK1":
		snapshot.Detail = &protocol.Snapshot_Questionnaire{
			Questionnaire: &protocol.Questionnaire{
				Status:    protocol.QuestionnaireStatus_QUESTIONNAIRE_STATUS_ANSWERED,
				Anonymous: new(false),
				Questions: []*protocol.QuestionnaireQuestion{
					{
						Prompt:  "Choose a value",
						Kind:    protocol.QuestionnaireQuestionKind_QUESTIONNAIRE_QUESTION_KIND_SINGLE_CHOICE,
						Choices: []string{"A", "B"},
					},
				},
			},
		}
	default:
		snapshot.Detail = &protocol.Snapshot_ResourceList{
			ResourceList: &protocol.ResourceList{},
		}
	}
	return snapshot, nil
}

func (s *fakeSource) Download(
	context.Context,
	string,
	string,
	string,
) (browser.DownloadResult, error) {
	if s.result != nil {
		return *s.result, s.fail
	}
	if s.fail != nil {
		return browser.DownloadResult{}, s.fail
	}
	return browser.DownloadResult{
		Snapshot: &protocol.Snapshot{
			MaterialId: &protocol.MaterialId{Value: "SRY1"},
			Detail: &protocol.Snapshot_ResourceList{
				ResourceList: &protocol.ResourceList{},
			},
		},
		Path:     s.path,
		Filename: "handout.pdf",
	}, nil
}

func TestBrowserFailureUsesTypedDetails(t *testing.T) {
	st := status.Convert(
		browserError(
			browser.Fail(
				protocol.FailureReason_FAILURE_REASON_AUTHENTICATION_REQUIRED,
				"login: required",
			),
		),
	)
	if st.Code() != codes.FailedPrecondition || len(st.Details()) != 1 {
		t.Fatalf("unstructured failure: %v", st)
	}
	if got := st.Proto().GetDetails()[0].GetTypeUrl(); got != "type.googleapis.com/kupotato.browserworker.v1.Failure" {
		t.Fatalf("unexpected failure type URL: %s", got)
	}
	failure, ok := st.Details()[0].(*protocol.Failure)
	if !ok || failure.Reason != protocol.FailureReason_FAILURE_REASON_AUTHENTICATION_REQUIRED ||
		failure.Message != "login: required" {
		t.Fatalf("failure lost its type: %v", st.Details())
	}
	if status.Code(
		browserError(browser.Fail(protocol.FailureReason(999), "invalid")),
	) != codes.Internal {
		t.Fatal("unknown failure reason crossed the worker boundary")
	}
}

func TestBrowserFailurePreservesTargets(t *testing.T) {
	for _, input := range []*browser.Failure{
		{
			Reason:  protocol.FailureReason_FAILURE_REASON_COURSE_NOT_FOUND,
			Message: "Missing course",
			Target:  &protocol.Failure_CourseId{CourseId: &protocol.CourseId{Value: "KOG2"}},
		},
		{
			Reason:  protocol.FailureReason_FAILURE_REASON_MATERIAL_NOT_FOUND,
			Message: "Missing material",
			Target:  &protocol.Failure_MaterialId{MaterialId: &protocol.MaterialId{Value: "SRY2"}},
		},
		{
			Reason:  protocol.FailureReason_FAILURE_REASON_RESOURCE_NOT_FOUND,
			Message: "Missing resource",
			Target:  &protocol.Failure_ResourceId{ResourceId: &protocol.ResourceId{Value: "SRS2"}},
		},
		{
			Reason:  protocol.FailureReason_FAILURE_REASON_UNSUPPORTED_RESOURCE,
			Message: "Unsupported resource",
			Target:  &protocol.Failure_ResourceId{ResourceId: &protocol.ResourceId{Value: "SRS2"}},
		},
	} {
		st := status.Convert(browserError(input))
		if st.Code() != codes.FailedPrecondition || len(st.Details()) != 1 {
			t.Fatalf("unstructured failure: %v", st)
		}
		failure, ok := st.Details()[0].(*protocol.Failure)
		if !ok || !proto.Equal(failure, (*protocol.Failure)(input)) {
			t.Fatalf("failure lost its target: %v", st.Details())
		}
	}
}

func TestGRPCContractsAndTransfer(t *testing.T) {
	if got := protocol.BrowserWorkerService_ServiceDesc.ServiceName; got != "kupotato.browserworker.v1.BrowserWorkerService" {
		t.Fatalf("unexpected service name: %s", got)
	}
	ctx := t.Context()
	root := t.TempDir()
	path := filepath.Join(root, "download")
	if err := os.WriteFile(path, []byte("file contents"), 0o600); err != nil {
		t.Fatal(err)
	}
	source := &fakeSource{path: path}
	worker, err := newSource(source, NewScheduler(ctx, 2), "https://slink.secioss.com")
	if err != nil {
		t.Fatal(err)
	}
	listener := bufconn.Listen(1 << 20)
	server := grpc.NewServer()
	protocol.RegisterBrowserWorkerServiceServer(server, worker)
	go func() { _ = server.Serve(listener) }()
	defer server.Stop()
	conn, err := grpc.NewClient(
		"passthrough:///bufconn",
		grpc.WithTransportCredentials(insecure.NewCredentials()),
		grpc.WithContextDialer(
			func(context.Context, string) (net.Conn, error) { return listener.Dial() },
		),
	)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = conn.Close() }()
	client := protocol.NewBrowserWorkerServiceClient(conn)
	listing, err := client.Courses(ctx, &protocol.CoursesRequest{})
	if err != nil || listing.AcademicYear != 2026 || len(listing.Courses) != 1 {
		t.Fatalf("course listing: %v %v", listing, err)
	}
	snapshot, err := client.Materials(
		ctx,
		&protocol.MaterialsRequest{CourseId: &protocol.CourseId{Value: "KOG1"}},
	)
	if err != nil ||
		snapshot.GetSnapshot().GetCourseMaterials().GetCourseId().GetValue() != "KOG1" ||
		snapshot.GetSnapshot().GetDetail() != nil {
		t.Fatalf("course materials snapshot lost: %v %v", snapshot, err)
	}
	resources, err := client.MaterialContents(ctx, &protocol.MaterialContentsRequest{
		MaterialId: &protocol.MaterialId{Value: "SRY1"},
	})
	if err != nil || resources.GetSnapshot().GetResourceList() == nil ||
		resources.GetSnapshot().GetMaterialId().GetValue() != "SRY1" {
		t.Fatalf("empty fetched resource list lost: %v %v", resources, err)
	}
	test, err := client.MaterialContents(ctx, &protocol.MaterialContentsRequest{
		MaterialId: &protocol.MaterialId{Value: "TES1"},
	})
	overview := test.GetSnapshot().GetTestOverview()
	if err != nil || overview == nil ||
		overview.GetStatus() != protocol.TestStatus_TEST_STATUS_NOT_STARTED ||
		overview.GetQuestionCount() != 3 ||
		overview.GetAttemptNumber() != 1 ||
		overview.RemainingAttempts == nil || overview.GetRemainingAttempts() != 0 ||
		overview.GetPrecautions() != "Submit within the time limit." ||
		overview.GetSubmissionDueAt().GetSeconds() != 42 ||
		test.GetSnapshot().GetResourceList() != nil {
		t.Fatalf("test overview lost: %v %v", test, err)
	}
	questionnaireResponse, err := client.MaterialContents(ctx, &protocol.MaterialContentsRequest{
		MaterialId: &protocol.MaterialId{Value: "ANK1"},
	})
	questionnaire := questionnaireResponse.GetSnapshot().GetQuestionnaire()
	if err != nil || questionnaire == nil ||
		questionnaire.GetStatus() != protocol.QuestionnaireStatus_QUESTIONNAIRE_STATUS_ANSWERED ||
		questionnaire.Anonymous == nil || questionnaire.GetAnonymous() {
		t.Fatalf("questionnaire lost: %v %v", questionnaireResponse, err)
	}
	questions := questionnaire.GetQuestions()
	if len(questions) != 1 || questions[0].GetPrompt() != "Choose a value" ||
		len(questions[0].GetChoices()) != 2 {
		t.Fatalf("questionnaire questions lost: %v", questions)
	}
	stream, err := client.Download(
		ctx,
		&protocol.DownloadRequest{
			MaterialId: &protocol.MaterialId{Value: "SRY1"},
			ResourceId: &protocol.ResourceId{Value: "SRS1"},
		},
	)
	if err != nil {
		t.Fatal(err)
	}
	header, err := stream.Recv()
	if err != nil || header.GetHeader().GetFile().GetFilename() != "handout.pdf" {
		t.Fatalf("download header: %v %v", header, err)
	}
	chunk, err := stream.Recv()
	if err != nil || string(chunk.GetChunk()) != "file contents" {
		t.Fatalf("download data: %v %v", chunk, err)
	}
	if _, err := stream.Recv(); !errors.Is(err, io.EOF) {
		t.Fatalf("expected end of download, got %v", err)
	}
	if _, err := os.Stat(path); !os.IsNotExist(err) {
		t.Fatalf("worker retained downloaded file: %v", err)
	}
	source.fail = &browser.Failure{
		Reason:  protocol.FailureReason_FAILURE_REASON_RESOURCE_NOT_FOUND,
		Message: "missing",
		Target: &protocol.Failure_ResourceId{
			ResourceId: &protocol.ResourceId{Value: "SRS1"},
		},
	}
	source.result = &browser.DownloadResult{Snapshot: &protocol.Snapshot{
		MaterialId: &protocol.MaterialId{Value: "SRY1"},
		Detail:     &protocol.Snapshot_ResourceList{ResourceList: &protocol.ResourceList{}},
	}}
	failureStream, err := client.Download(
		ctx,
		&protocol.DownloadRequest{
			MaterialId: &protocol.MaterialId{Value: "SRY1"},
			ResourceId: &protocol.ResourceId{Value: "SRS1"},
		},
	)
	if err != nil {
		t.Fatal(err)
	}
	failurePart, err := failureStream.Recv()
	if err != nil || failurePart.GetHeader().GetSnapshot().GetMaterialId().GetValue() != "SRY1" ||
		failurePart.GetHeader().
			GetFailure().
			GetReason() !=
			protocol.FailureReason_FAILURE_REASON_RESOURCE_NOT_FOUND {
		t.Fatalf("partial download failure lost its snapshot or reason: %v %v", failurePart, err)
	}
	if failurePart.GetHeader().GetFailure().GetResourceId().GetValue() != "SRS1" {
		t.Fatalf("partial download failure lost its resource ID: %v", failurePart)
	}
	if _, err := failureStream.Recv(); !errors.Is(err, io.EOF) {
		t.Fatalf("expected end of partial failure, got %v", err)
	}
	for _, test := range []struct {
		name    string
		failure error
		code    codes.Code
	}{
		{"authentication", browser.Fail(protocol.FailureReason_FAILURE_REASON_AUTHENTICATION_REQUIRED, "login required"), codes.FailedPrecondition},
		{"source", browser.Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "source failed"), codes.FailedPrecondition},
		{"cancellation", context.Canceled, codes.Canceled},
		{"missing snapshot", nil, codes.Internal},
	} {
		t.Run(test.name, func(t *testing.T) {
			source.result = &browser.DownloadResult{}
			source.fail = test.failure
			stream, err := client.Download(ctx, &protocol.DownloadRequest{
				MaterialId: &protocol.MaterialId{Value: "SRY1"},
				ResourceId: &protocol.ResourceId{Value: "SRS1"},
			})
			if err != nil {
				t.Fatal(err)
			}
			part, err := stream.Recv()
			st := status.Convert(err)
			if part != nil || st.Code() != test.code {
				t.Fatalf("expected an RPC failure before any header, got %v %v", part, err)
			}
			if failure, ok := errors.AsType[*browser.Failure](test.failure); ok {
				if len(st.Details()) != 1 ||
					!proto.Equal(
						st.Details()[0].(*protocol.Failure),
						(*protocol.Failure)(failure),
					) {
					t.Fatalf("failure details lost: %v", st.Details())
				}
			}
		})
	}
	if _, err := client.SetSSOCookies(
		ctx,
		&protocol.SetSSOCookiesRequest{
			Cookies: []*browsercookie.Cookie{{Name: "bad", Domain: "evil.example"}},
		},
	); status.Code(err) != codes.InvalidArgument {
		t.Fatalf("unscoped cookie accepted: %v", err)
	}
	if _, err := client.SetSSOCookies(
		ctx,
		&protocol.SetSSOCookiesRequest{
			Cookies: []*browsercookie.Cookie{
				{
					Name:     "sso",
					Domain:   "slink.secioss.com",
					SameSite: browsercookie.CookieSameSite(999),
				},
			},
		},
	); status.Code(err) != codes.InvalidArgument {
		t.Fatalf("unrecognized cookie enum accepted: %v", err)
	}
	if _, err := client.Materials(
		ctx,
		&protocol.MaterialsRequest{},
	); status.Code(err) != codes.InvalidArgument {
		t.Fatalf("missing course ID accepted: %v", err)
	}
	expires := timestamppb.New(time.Date(2026, 11, 1, 0, 0, 0, 0, time.UTC))
	_, err = client.SetSSOCookies(
		ctx,
		&protocol.SetSSOCookiesRequest{
			Cookies: []*browsercookie.Cookie{
				{
					Name:         "sso",
					Domain:       "slink.secioss.com",
					SameSite:     browsercookie.CookieSameSite_COOKIE_SAME_SITE_LAX,
					Priority:     browsercookie.CookiePriority_COOKIE_PRIORITY_HIGH,
					SourceScheme: browsercookie.CookieSourceScheme_COOKIE_SOURCE_SCHEME_SECURE,
					Expires:      expires,
				},
			},
		},
	)
	if err != nil {
		t.Fatal(err)
	}
	cookies, err := worker.SSOCookies(ctx)
	if err != nil || len(cookies) != 1 || cookies[0].SameSite != "Lax" ||
		cookies[0].Priority != "High" ||
		cookies[0].Expires == nil ||
		!cookies[0].Expires.Time().Equal(expires.AsTime()) {
		t.Fatalf("cookie metadata changed: %v %v", cookies, err)
	}
}
