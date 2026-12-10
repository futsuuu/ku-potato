# Serve a saved Google Drive file

- **Method:** `GET`
- **Path:** `/google-drive/files/{fileId}/file`
- **Operation ID:** `getGoogleDriveSavedFile`

Serves verified Google Drive content without downloading missing files. The ETag identifies both the content and the filename. Date-based conditions are ignored.

## Effective servers

- `/`

## Path parameters

- **`fileId` (required)**: `string`, minLength: `1`, maxLength: `256`, pattern: `^[A-Za-z0-9_-]+$`

## Header parameters

- **`Range`**: `string | null`
- **`If-Range`**: `string | null`

  Apply Range only if the saved file's ETag matches.
- **`If-None-Match`**: `string | null`
- **`If-Match`**: `string | null`

## Responses

### 200

**Content type:** `application/octet-stream`

`string`, format: `binary`

### 206

**Content type:** `application/octet-stream`

`string`, format: `binary`

### 304

### 400, 403, 404, 500

- `400`
- `403`
- `404`
- `500`

**Content type:** `application/json`

schema: [ErrorBody](schemas/ErrorBody.md)

- **`error` (required)**: [HttpError](schemas/HttpError.md)

  A failure to handle an HTTP request, not the outcome of a streamed operation.

### 412 A request precondition failed.

### 416

[API index](README.md)
