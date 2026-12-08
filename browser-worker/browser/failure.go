package browser

import "github.com/futsuuu/ku-potato/browser-worker/protocol"

type Failure protocol.Failure

func (f *Failure) Error() string { return f.Message }

func Fail(reason protocol.FailureReason, message string) error {
	return &Failure{Reason: reason, Message: message}
}

type DownloadResult struct {
	Snapshot            *protocol.Snapshot
	Path, Filename, URL string
}
