package browserworker

import (
	"context"
	"errors"
	"io"
	"net/url"
	"os"
	"regexp"
	"strings"
	"sync"

	"github.com/chromedp/cdproto/cdp"
	"github.com/chromedp/cdproto/network"
	chromedp "github.com/futsuuu/ku-potato/browser-worker/browser"
	"github.com/futsuuu/ku-potato/browser-worker/protocol"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/status"
)

var (
	materialID = regexp.MustCompile(`^[A-Z]+\d+$`)
	resourceID = regexp.MustCompile(`^SRS\d+$`)
)

type source interface {
	Courses(context.Context) (*protocol.CoursesResponse, error)
	Materials(context.Context, string) (*protocol.Snapshot, error)
	MaterialContents(context.Context, string, string) (*protocol.Snapshot, error)
	Download(context.Context, string, string, string) (chromedp.DownloadResult, error)
}

type Server struct {
	protocol.UnimplementedBrowserWorkerServiceServer
	browser   source
	scheduler *Scheduler
	mu        sync.Mutex
	cookies   []*network.CookieParam
	ssoHost   string
}

func NewServer(browser *chromedp.Browser, queue *Scheduler, ssoURL string) (*Server, error) {
	s, err := newSource(browser, queue, ssoURL)
	if err == nil {
		browser.UseCookieSource(s)
	}
	return s, err
}

func newSource(browser source, queue *Scheduler, ssoURL string) (*Server, error) {
	u, err := url.Parse(ssoURL)
	if err != nil || u.Hostname() == "" {
		return nil, errors.New("invalid SSO URL")
	}
	return &Server{browser: browser, scheduler: queue, ssoHost: u.Hostname()}, nil
}

func (s *Server) SSOCookies(context.Context) ([]*network.CookieParam, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return append([]*network.CookieParam(nil), s.cookies...), nil
}

func (s *Server) RenewSSOCookies(ctx context.Context) ([]*network.CookieParam, error) {
	return s.SSOCookies(ctx)
}

func (s *Server) SetSSOCookies(
	ctx context.Context,
	request *protocol.SetSSOCookiesRequest,
) (*protocol.SetSSOCookiesResponse, error) {
	params := make([]*network.CookieParam, 0, len(request.GetCookies()))
	for _, cookie := range request.GetCookies() {
		host := strings.TrimPrefix(cookie.GetDomain(), ".")
		if host == "" || (host != s.ssoHost && !strings.HasSuffix(s.ssoHost, "."+host)) ||
			cookie.GetName() == "" {
			return nil, status.Error(codes.InvalidArgument, "invalid SSO cookie")
		}
		param := &network.CookieParam{
			Name:       cookie.GetName(),
			Value:      cookie.GetValue(),
			Domain:     cookie.GetDomain(),
			Path:       cookie.GetPath(),
			Secure:     cookie.GetSecure(),
			HTTPOnly:   cookie.GetHttpOnly(),
			SourcePort: cookie.GetSourcePort(),
		}
		switch cookie.GetSameSite() {
		case protocol.CookieSameSite_COOKIE_SAME_SITE_UNSPECIFIED:
		case protocol.CookieSameSite_COOKIE_SAME_SITE_STRICT:
			param.SameSite = network.CookieSameSiteStrict
		case protocol.CookieSameSite_COOKIE_SAME_SITE_LAX:
			param.SameSite = network.CookieSameSiteLax
		case protocol.CookieSameSite_COOKIE_SAME_SITE_NONE:
			param.SameSite = network.CookieSameSiteNone
		default:
			return nil, status.Error(codes.InvalidArgument, "invalid SSO cookie")
		}
		switch cookie.GetPriority() {
		case protocol.CookiePriority_COOKIE_PRIORITY_UNSPECIFIED:
		case protocol.CookiePriority_COOKIE_PRIORITY_LOW:
			param.Priority = network.CookiePriorityLow
		case protocol.CookiePriority_COOKIE_PRIORITY_MEDIUM:
			param.Priority = network.CookiePriorityMedium
		case protocol.CookiePriority_COOKIE_PRIORITY_HIGH:
			param.Priority = network.CookiePriorityHigh
		default:
			return nil, status.Error(codes.InvalidArgument, "invalid SSO cookie")
		}
		switch cookie.GetSourceScheme() {
		case protocol.CookieSourceScheme_COOKIE_SOURCE_SCHEME_UNSPECIFIED:
		case protocol.CookieSourceScheme_COOKIE_SOURCE_SCHEME_UNSET:
			param.SourceScheme = network.CookieSourceSchemeUnset
		case protocol.CookieSourceScheme_COOKIE_SOURCE_SCHEME_NON_SECURE:
			param.SourceScheme = network.CookieSourceSchemeNonSecure
		case protocol.CookieSourceScheme_COOKIE_SOURCE_SCHEME_SECURE:
			param.SourceScheme = network.CookieSourceSchemeSecure
		default:
			return nil, status.Error(codes.InvalidArgument, "invalid SSO cookie")
		}
		if key := cookie.GetPartitionKey(); key != nil {
			param.PartitionKey = &network.CookiePartitionKey{
				TopLevelSite:         key.GetTopLevelSite(),
				HasCrossSiteAncestor: key.GetHasCrossSiteAncestor(),
			}
		}
		if expires := cookie.GetExpires(); expires != nil {
			if expires.CheckValid() != nil {
				return nil, status.Error(codes.InvalidArgument, "invalid SSO cookie expiration")
			}
			expiry := cdp.TimeSinceEpoch(expires.AsTime())
			param.Expires = &expiry
		}
		params = append(params, param)
	}
	s.mu.Lock()
	s.cookies = params
	s.mu.Unlock()
	return &protocol.SetSSOCookiesResponse{}, nil
}

func browserError(err error) error {
	if err == nil {
		return nil
	}
	if errors.Is(err, context.Canceled) {
		return status.Error(codes.Canceled, "operation canceled")
	}
	if errors.Is(err, context.DeadlineExceeded) {
		return status.Error(codes.DeadlineExceeded, "operation timed out")
	}
	if failure, ok := errors.AsType[*chromedp.Failure](err); ok {
		if failure.Reason == protocol.FailureReason_FAILURE_REASON_UNSPECIFIED ||
			protocol.FailureReason_name[int32(failure.Reason)] == "" {
			return status.Error(codes.Internal, "unrecognized browser failure")
		}
		withDetails, detailErr := status.New(codes.FailedPrecondition, failure.Message).
			WithDetails((*protocol.Failure)(failure))
		if detailErr != nil {
			return status.Error(codes.Internal, "browser failure encoding failed")
		}
		return withDetails.Err()
	}
	return status.Error(codes.Internal, "browser operation failed")
}

func requestCourseID(value *protocol.CourseId, optional bool) (string, error) {
	if value == nil && optional {
		return "", nil
	}
	if value == nil || value.GetValue() == "" || len(value.GetValue()) > 200 {
		return "", status.Error(codes.InvalidArgument, "invalid course ID")
	}
	return value.GetValue(), nil
}

func materialIDValue(value *protocol.MaterialId) (string, error) {
	if value == nil || !materialID.MatchString(value.GetValue()) {
		return "", status.Error(codes.InvalidArgument, "invalid material ID")
	}
	return value.GetValue(), nil
}

func resourceIDValue(value *protocol.ResourceId) (string, error) {
	if value == nil || !resourceID.MatchString(value.GetValue()) {
		return "", status.Error(codes.InvalidArgument, "invalid resource ID")
	}
	return value.GetValue(), nil
}

func (s *Server) Courses(
	ctx context.Context,
	_ *protocol.CoursesRequest,
) (*protocol.CoursesResponse, error) {
	result, err := s.scheduler.Run(
		ctx,
		"courses",
		func(ctx context.Context) (any, error) { return s.browser.Courses(ctx) },
	)
	if err != nil {
		return nil, browserError(err)
	}
	listing, ok := result.(*protocol.CoursesResponse)
	if !ok || listing == nil {
		return nil, status.Error(codes.Internal, "invalid browser listing")
	}
	return listing, nil
}

func (s *Server) Materials(
	ctx context.Context,
	req *protocol.MaterialsRequest,
) (*protocol.MaterialsResponse, error) {
	id, err := requestCourseID(req.GetCourseId(), false)
	if err != nil {
		return nil, err
	}
	result, err := s.scheduler.Run(
		ctx,
		"materials:"+id,
		func(ctx context.Context) (any, error) { return s.browser.Materials(ctx, id) },
	)
	if err != nil {
		return nil, browserError(err)
	}
	snapshot, ok := result.(*protocol.Snapshot)
	if !ok || snapshot == nil {
		return nil, status.Error(codes.Internal, "invalid browser snapshot")
	}
	return &protocol.MaterialsResponse{Snapshot: snapshot}, nil
}

func (s *Server) MaterialContents(
	ctx context.Context,
	req *protocol.MaterialContentsRequest,
) (*protocol.MaterialContentsResponse, error) {
	material, err := materialIDValue(req.GetMaterialId())
	if err != nil {
		return nil, err
	}
	preferred, err := requestCourseID(req.GetPreferredCourseId(), true)
	if err != nil {
		return nil, err
	}
	result, err := s.scheduler.Run(
		ctx,
		"material-contents:"+material+":"+preferred,
		func(ctx context.Context) (any, error) {
			return s.browser.MaterialContents(ctx, material, preferred)
		},
	)
	if err != nil {
		return nil, browserError(err)
	}
	snapshot, ok := result.(*protocol.Snapshot)
	if !ok || snapshot == nil {
		return nil, status.Error(codes.Internal, "invalid browser snapshot")
	}
	return &protocol.MaterialContentsResponse{Snapshot: snapshot}, nil
}

func (s *Server) Download(
	req *protocol.DownloadRequest,
	stream protocol.BrowserWorkerService_DownloadServer,
) error {
	material, err := materialIDValue(req.GetMaterialId())
	if err != nil {
		return err
	}
	resource, err := resourceIDValue(req.GetResourceId())
	if err != nil {
		return err
	}
	preferred, err := requestCourseID(req.GetPreferredCourseId(), true)
	if err != nil {
		return err
	}
	value, err := s.scheduler.Run(stream.Context(), "", func(ctx context.Context) (any, error) {
		return s.browser.Download(ctx, material, resource, preferred)
	})
	if value == nil {
		return browserError(err)
	}
	result := value.(chromedp.DownloadResult)
	if result.Path != "" {
		defer func() { _ = os.Remove(result.Path) }()
	}
	if result.Snapshot == nil {
		// Before a listing exists, send the RPC error directly. A fabricated
		// snapshot hides authentication failures behind a decoding error.
		if err != nil {
			return browserError(err)
		}
		return status.Error(codes.Internal, "missing browser download snapshot")
	}
	header := &protocol.DownloadHeader{Snapshot: result.Snapshot}
	if err == nil && result.Path == "" && result.URL == "" {
		err = chromedp.Fail(protocol.FailureReason_FAILURE_REASON_SOURCE, "資料が取得できませんでした。")
	}
	if err != nil {
		var failure *chromedp.Failure
		if !errors.As(err, &failure) ||
			failure.Reason == protocol.FailureReason_FAILURE_REASON_UNSPECIFIED ||
			protocol.FailureReason_name[int32(failure.Reason)] == "" {
			return browserError(err)
		}
		header.Outcome = &protocol.DownloadHeader_Failure{
			Failure: (*protocol.Failure)(failure),
		}
	} else if result.URL != "" && result.Path == "" {
		header.Outcome = &protocol.DownloadHeader_ExternalUrl{ExternalUrl: result.URL}
	} else if result.Path != "" && result.URL == "" && result.Filename != "" {
		info, statErr := os.Stat(result.Path)
		if statErr != nil {
			return browserError(statErr)
		}
		header.Outcome = &protocol.DownloadHeader_File{
			File: &protocol.FileDownload{Filename: result.Filename, ByteSize: info.Size()},
		}
	} else {
		return status.Error(codes.Internal, "invalid browser download")
	}
	if err := stream.Send(
		&protocol.DownloadResponse{Part: &protocol.DownloadResponse_Header{Header: header}},
	); err != nil {
		return err
	}
	if header.GetFile() == nil {
		return nil
	}
	file, err := os.Open(result.Path)
	if err != nil {
		return browserError(err)
	}
	defer func() { _ = file.Close() }()
	buffer := make([]byte, 64<<10)
	for {
		size, err := file.Read(buffer)
		if size > 0 {
			if sendErr := stream.Send(
				&protocol.DownloadResponse{
					Part: &protocol.DownloadResponse_Chunk{Chunk: buffer[:size]},
				},
			); sendErr != nil {
				return sendErr
			}
		}
		if err == io.EOF {
			return nil
		}
		if err != nil {
			return browserError(err)
		}
	}
}
