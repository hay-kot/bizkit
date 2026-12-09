package client

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestFeedPatchLeavesOutUnsetNullablesAndSendsNull(t *testing.T) {
	var bodies []string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		bodies = append(bodies, string(raw))
		if got := r.Header.Get("Authorization"); got != "Bearer bk_x" {
			t.Errorf("Authorization = %q", got)
		}
		_, _ = w.Write([]byte(`{}`))
	}))
	defer srv.Close()
	c, err := New(srv.URL+"/", "bk_x", "", nil)
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	steps := []UpdateFeed{
		{Name: Ptr("n")},
		{RetentionDays: Null[int64](), EventIDFrom: Null[EventIDSource]()},
		{RetentionCount: Value(int64(5)), EventIDFrom: Value(EventIDSource{Header: Ptr("X-Id")})},
	}
	for _, step := range steps {
		if _, err := c.UpdateFeed(ctx, "ws", "p", "f", step); err != nil {
			t.Fatal(err)
		}
	}
	want := []string{
		`{"name":"n"}`,
		`{"event_id_from":null,"retention_days":null}`,
		`{"event_id_from":{"header":"X-Id"},"retention_count":5}`,
	}
	for i := range want {
		if bodies[i] != want[i] {
			t.Errorf("body %d = %s, want %s", i, bodies[i], want[i])
		}
	}
}

func TestErrorsCarryTheBodyAndNotFound(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/api/v1/workspaces/ws/projects/p/forms/gone" {
			w.WriteHeader(http.StatusNotFound)
			_, _ = w.Write([]byte(`{"error":{"code":"not_found","message":"no such form"}}`))
			return
		}
		w.WriteHeader(http.StatusUnprocessableEntity)
		_, _ = w.Write([]byte(`{"error":{"code":"invalid","message":"check the fields","fields":{"name":["is empty"]}}}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "", nil)
	_, err := c.GetForm(context.Background(), "ws", "p", "gone")
	if !IsNotFound(err) {
		t.Fatalf("want not found, got %v", err)
	}
	_, err = c.CreateForm(context.Background(), "ws", "p", CreateForm{})
	if IsNotFound(err) || err == nil {
		t.Fatalf("want a 422, got %v", err)
	}
	if got := err.Error(); got != "bizkit API: 422 invalid: check the fields\n  name: is empty" {
		t.Errorf("message = %q", got)
	}
}

func TestNewRejectsAnEndpointWithoutScheme(t *testing.T) {
	if _, err := New("bizkit.example.com", "k", "", nil); err == nil {
		t.Fatal("want an error")
	}
}

func TestGetSecretFindsItInTheListOrIsNotFound(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/api/v1/workspaces/ws/projects/p/secrets" {
			t.Errorf("unexpected %s %s", r.Method, r.URL)
		}
		_, _ = w.Write([]byte(`{"items":[{"name":"TOKEN","created_at":"2026-11-28T00:00:00Z","updated_at":"2026-11-29T00:00:00Z"}]}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "", nil)
	secret, err := c.GetSecret(context.Background(), "ws", "p", "TOKEN")
	if err != nil || secret.UpdatedAt != "2026-11-29T00:00:00Z" {
		t.Fatalf("got %+v, %v", secret, err)
	}
	if _, err := c.GetSecret(context.Background(), "ws", "p", "gone"); !IsNotFound(err) {
		t.Fatalf("want not found, got %v", err)
	}
}
