# Log in to Google and save the session

- **Method:** `POST`
- **Path:** `/auth/google/login`
- **Operation ID:** `googleLogin`

Valid requests return HTTP 200 with an SSE stream. The server sends zero or more running status events and one final status event (succeeded, blocked, cancelled, or failed). Exactly one result or error event follows the final status, then the stream closes. Operation outcomes do not change the HTTP status: authentication-required is blocked, cancelled is cancelled, and other errors are failed. HTTP errors describe request rejection before streaming. Disconnecting detaches observation; execution continues. Repeat the request to observe equivalent active work.

## Effective servers

- `/`

## Request body

**Required:** `true`

**Content type:** `application/json`

schema: [AuthenticationInput](schemas/AuthenticationInput.md), no additional properties

Set interactive to allow manual authentication in a visible browser on the server machine.

- **`interactive`**: `boolean`, default: `false`

## Responses

### 200

**Content type:** `text/event-stream`

array of [StreamEvent\_Authentication](schemas/StreamEvent_Authentication.md)

### 400, 403, 413

- `400`
- `403`
- `413`

**Content type:** `application/json`

schema: [ErrorBody](schemas/ErrorBody.md)

- **`error` (required)**: [HttpError](schemas/HttpError.md)

  A failure to handle an HTTP request, not the outcome of a streamed operation.

[API index](README.md)
