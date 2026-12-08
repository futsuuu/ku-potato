package userbrowser

import (
	"context"
	"errors"

	"github.com/chromedp/cdproto/network"
	chromedp "github.com/futsuuu/ku-potato/user-browser/browser"
	"github.com/futsuuu/ku-potato/user-browser/protocol"
	"google.golang.org/grpc/codes"
	"google.golang.org/grpc/status"
)

type authentication interface {
	Login(context.Context, bool) error
	Status(context.Context) (bool, error)
}
type kogakuinSSOAuthentication interface {
	authentication
	RegisterWebAuthn(context.Context, bool) error
	WebAuthnRegistrationStatus(context.Context) (chromedp.RegistrationResult, error)
	DeleteWebAuthn(context.Context) error
	SSOCookies(context.Context) ([]*network.CookieParam, error)
	RenewSSOCookies(context.Context) ([]*network.CookieParam, error)
}
type googleAuthentication interface {
	authentication
	Cookies(context.Context) ([]*network.CookieParam, error)
}

type Server struct {
	protocol.UnimplementedUserBrowserServiceServer
	kogakuinSSO kogakuinSSOAuthentication
	google      googleAuthentication
}

func NewServer(kogakuinSSO kogakuinSSOAuthentication, google googleAuthentication) *Server {
	return &Server{kogakuinSSO: kogakuinSSO, google: google}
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
	if failure, ok := errors.AsType[*chromedp.Error](err); ok {
		reason := map[string]protocol.FailureReason{
			"authentication-required": protocol.FailureReason_FAILURE_REASON_AUTHENTICATION_REQUIRED,
			"authentication-storage":  protocol.FailureReason_FAILURE_REASON_AUTHENTICATION_STORAGE,
			"browser-start":           protocol.FailureReason_FAILURE_REASON_BROWSER_START,
			"source":                  protocol.FailureReason_FAILURE_REASON_SOURCE,
			"conflict":                protocol.FailureReason_FAILURE_REASON_CONFLICT,
		}[failure.Reason]
		if reason == protocol.FailureReason_FAILURE_REASON_UNSPECIFIED {
			return status.Error(codes.Internal, "unrecognized browser failure")
		}
		result, detailErr := status.New(codes.FailedPrecondition, failure.Message).
			WithDetails(&protocol.Failure{Reason: reason, Message: failure.Message})
		if detailErr != nil {
			return status.Error(codes.Internal, "browser failure encoding failed")
		}
		return result.Err()
	}
	// CDP and filesystem errors can contain credential material or private paths.
	return status.Error(codes.Internal, "user browser operation failed")
}

func (s *Server) provider(provider protocol.Provider) (authentication, error) {
	switch provider {
	case protocol.Provider_PROVIDER_KOGAKUIN_SSO:
		return s.kogakuinSSO, nil
	case protocol.Provider_PROVIDER_GOOGLE:
		return s.google, nil
	case protocol.Provider_PROVIDER_UNSPECIFIED:
		return nil, status.Error(codes.InvalidArgument, "missing authentication provider")
	default:
		return nil, status.Error(codes.InvalidArgument, "invalid authentication provider")
	}
}

func (s *Server) Login(
	ctx context.Context,
	request *protocol.LoginRequest,
) (*protocol.LoginResponse, error) {
	auth, err := s.provider(request.GetProvider())
	if err != nil {
		return nil, err
	}
	return &protocol.LoginResponse{}, browserError(auth.Login(ctx, request.GetInteractive()))
}

func (s *Server) Status(
	ctx context.Context,
	request *protocol.StatusRequest,
) (*protocol.StatusResponse, error) {
	auth, err := s.provider(request.GetProvider())
	if err != nil {
		return nil, err
	}
	ok, err := auth.Status(ctx)
	return &protocol.StatusResponse{Authenticated: ok}, browserError(err)
}

func (s *Server) RegisterWebAuthn(
	ctx context.Context,
	request *protocol.RegisterWebAuthnRequest,
) (*protocol.RegisterWebAuthnResponse, error) {
	return &protocol.RegisterWebAuthnResponse{}, browserError(
		s.kogakuinSSO.RegisterWebAuthn(ctx, request.GetInteractive()),
	)
}

func (s *Server) WebAuthnRegistrationStatus(
	ctx context.Context,
	_ *protocol.WebAuthnRegistrationStatusRequest,
) (*protocol.WebAuthnRegistrationStatusResponse, error) {
	result, err := s.kogakuinSSO.WebAuthnRegistrationStatus(ctx)
	return &protocol.WebAuthnRegistrationStatusResponse{
		Registered: result.Registered,
	}, browserError(
		err,
	)
}

func (s *Server) DeleteWebAuthn(
	ctx context.Context,
	_ *protocol.DeleteWebAuthnRequest,
) (*protocol.DeleteWebAuthnResponse, error) {
	return &protocol.DeleteWebAuthnResponse{}, browserError(s.kogakuinSSO.DeleteWebAuthn(ctx))
}

func (s *Server) SSOCookies(
	ctx context.Context,
	request *protocol.SSOCookiesRequest,
) (*protocol.SSOCookiesResponse, error) {
	var cookies []*network.CookieParam
	var err error
	if request.GetRenew() {
		cookies, err = s.kogakuinSSO.RenewSSOCookies(ctx)
	} else {
		cookies, err = s.kogakuinSSO.SSOCookies(ctx)
	}
	if err != nil {
		return nil, browserError(err)
	}
	encoded, err := encodeCookies(cookies)
	return &protocol.SSOCookiesResponse{Cookies: encoded}, err
}

func (s *Server) GoogleCookies(
	ctx context.Context,
	_ *protocol.GoogleCookiesRequest,
) (*protocol.GoogleCookiesResponse, error) {
	cookies, err := s.google.Cookies(ctx)
	if err != nil {
		return nil, browserError(err)
	}
	encoded, err := encodeCookies(cookies)
	return &protocol.GoogleCookiesResponse{Cookies: encoded}, err
}
