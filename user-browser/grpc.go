package userbrowser

import (
	"context"
	"errors"

	"github.com/chromedp/cdproto/network"
	chromedp "github.com/futsuuu/ku-potato/user-browser/browser"
	userproto "github.com/futsuuu/ku-potato/user-browser/protocol"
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
	userproto.UnimplementedUserBrowserServiceServer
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
		reason := map[string]userproto.FailureReason{
			"authentication-required": userproto.FailureReason_FAILURE_REASON_AUTHENTICATION_REQUIRED,
			"authentication-storage":  userproto.FailureReason_FAILURE_REASON_AUTHENTICATION_STORAGE,
			"browser-start":           userproto.FailureReason_FAILURE_REASON_BROWSER_START,
			"source":                  userproto.FailureReason_FAILURE_REASON_SOURCE,
			"conflict":                userproto.FailureReason_FAILURE_REASON_CONFLICT,
		}[failure.Reason]
		if reason == userproto.FailureReason_FAILURE_REASON_UNSPECIFIED {
			return status.Error(codes.Internal, "unrecognized browser failure")
		}
		result, detailErr := status.New(codes.FailedPrecondition, failure.Message).
			WithDetails(&userproto.Failure{Reason: reason, Message: failure.Message})
		if detailErr != nil {
			return status.Error(codes.Internal, "browser failure encoding failed")
		}
		return result.Err()
	}
	// CDP and filesystem errors can contain credential material or private paths.
	return status.Error(codes.Internal, "user browser operation failed")
}

func (s *Server) provider(provider userproto.Provider) (authentication, error) {
	switch provider {
	case userproto.Provider_PROVIDER_KOGAKUIN_SSO:
		return s.kogakuinSSO, nil
	case userproto.Provider_PROVIDER_GOOGLE:
		return s.google, nil
	case userproto.Provider_PROVIDER_UNSPECIFIED:
		return nil, status.Error(codes.InvalidArgument, "missing authentication provider")
	default:
		return nil, status.Error(codes.InvalidArgument, "invalid authentication provider")
	}
}

func (s *Server) Login(
	ctx context.Context,
	request *userproto.LoginRequest,
) (*userproto.LoginResponse, error) {
	auth, err := s.provider(request.GetProvider())
	if err != nil {
		return nil, err
	}
	return &userproto.LoginResponse{}, browserError(auth.Login(ctx, request.GetInteractive()))
}

func (s *Server) Status(
	ctx context.Context,
	request *userproto.StatusRequest,
) (*userproto.StatusResponse, error) {
	auth, err := s.provider(request.GetProvider())
	if err != nil {
		return nil, err
	}
	ok, err := auth.Status(ctx)
	return &userproto.StatusResponse{Authenticated: ok}, browserError(err)
}

func (s *Server) RegisterWebAuthn(
	ctx context.Context,
	request *userproto.RegisterWebAuthnRequest,
) (*userproto.RegisterWebAuthnResponse, error) {
	return &userproto.RegisterWebAuthnResponse{}, browserError(
		s.kogakuinSSO.RegisterWebAuthn(ctx, request.GetInteractive()),
	)
}

func (s *Server) WebAuthnRegistrationStatus(
	ctx context.Context,
	_ *userproto.WebAuthnRegistrationStatusRequest,
) (*userproto.WebAuthnRegistrationStatusResponse, error) {
	result, err := s.kogakuinSSO.WebAuthnRegistrationStatus(ctx)
	return &userproto.WebAuthnRegistrationStatusResponse{
		Registered: result.Registered,
	}, browserError(
		err,
	)
}

func (s *Server) DeleteWebAuthn(
	ctx context.Context,
	_ *userproto.DeleteWebAuthnRequest,
) (*userproto.DeleteWebAuthnResponse, error) {
	return &userproto.DeleteWebAuthnResponse{}, browserError(s.kogakuinSSO.DeleteWebAuthn(ctx))
}

func (s *Server) SSOCookies(
	ctx context.Context,
	request *userproto.SSOCookiesRequest,
) (*userproto.SSOCookiesResponse, error) {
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
	return &userproto.SSOCookiesResponse{Cookies: encoded}, err
}

func (s *Server) GoogleCookies(
	ctx context.Context,
	_ *userproto.GoogleCookiesRequest,
) (*userproto.GoogleCookiesResponse, error) {
	cookies, err := s.google.Cookies(ctx)
	if err != nil {
		return nil, browserError(err)
	}
	encoded, err := encodeCookies(cookies)
	return &userproto.GoogleCookiesResponse{Cookies: encoded}, err
}
