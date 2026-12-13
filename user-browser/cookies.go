package userbrowser

import (
	"github.com/chromedp/cdproto/network"
	"github.com/futsuuu/ku-potato/internal/browsercookie"
	chromedp "github.com/futsuuu/ku-potato/user-browser/browser"
	"google.golang.org/protobuf/types/known/timestamppb"
)

func encodeCookie(cookie *network.CookieParam) (*browsercookie.Cookie, error) {
	part := &browsercookie.Cookie{
		Name:       cookie.Name,
		Value:      cookie.Value,
		Domain:     cookie.Domain,
		Path:       cookie.Path,
		Secure:     cookie.Secure,
		HttpOnly:   cookie.HTTPOnly,
		SourcePort: cookie.SourcePort,
	}
	switch cookie.SameSite {
	case "":
		part.SameSite = browsercookie.CookieSameSite_COOKIE_SAME_SITE_UNSPECIFIED
	case network.CookieSameSiteStrict:
		part.SameSite = browsercookie.CookieSameSite_COOKIE_SAME_SITE_STRICT
	case network.CookieSameSiteLax:
		part.SameSite = browsercookie.CookieSameSite_COOKIE_SAME_SITE_LAX
	case network.CookieSameSiteNone:
		part.SameSite = browsercookie.CookieSameSite_COOKIE_SAME_SITE_NONE
	default:
		return nil, chromedp.Fail("source", "認証Cookieが不正です。")
	}
	switch cookie.Priority {
	case "":
		part.Priority = browsercookie.CookiePriority_COOKIE_PRIORITY_UNSPECIFIED
	case network.CookiePriorityLow:
		part.Priority = browsercookie.CookiePriority_COOKIE_PRIORITY_LOW
	case network.CookiePriorityMedium:
		part.Priority = browsercookie.CookiePriority_COOKIE_PRIORITY_MEDIUM
	case network.CookiePriorityHigh:
		part.Priority = browsercookie.CookiePriority_COOKIE_PRIORITY_HIGH
	default:
		return nil, chromedp.Fail("source", "認証Cookieが不正です。")
	}
	switch cookie.SourceScheme {
	case "":
		part.SourceScheme = browsercookie.CookieSourceScheme_COOKIE_SOURCE_SCHEME_UNSPECIFIED
	case network.CookieSourceSchemeUnset:
		part.SourceScheme = browsercookie.CookieSourceScheme_COOKIE_SOURCE_SCHEME_UNSET
	case network.CookieSourceSchemeNonSecure:
		part.SourceScheme = browsercookie.CookieSourceScheme_COOKIE_SOURCE_SCHEME_NON_SECURE
	case network.CookieSourceSchemeSecure:
		part.SourceScheme = browsercookie.CookieSourceScheme_COOKIE_SOURCE_SCHEME_SECURE
	default:
		return nil, chromedp.Fail("source", "認証Cookieが不正です。")
	}
	if cookie.PartitionKey != nil {
		part.PartitionKey = &browsercookie.PartitionKey{
			TopLevelSite:         cookie.PartitionKey.TopLevelSite,
			HasCrossSiteAncestor: cookie.PartitionKey.HasCrossSiteAncestor,
		}
	}
	if cookie.Expires != nil {
		part.Expires = timestamppb.New(cookie.Expires.Time())
	}
	return part, nil
}

func encodeCookies(cookies []*network.CookieParam) ([]*browsercookie.Cookie, error) {
	var result []*browsercookie.Cookie
	for _, cookie := range cookies {
		if cookie == nil {
			continue
		}
		part, err := encodeCookie(cookie)
		if err != nil {
			return nil, browserError(err)
		}
		result = append(result, part)
	}
	return result, nil
}
