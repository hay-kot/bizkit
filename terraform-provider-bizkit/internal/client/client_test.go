package client

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestPatchLeavesOutUnsetNullablesAndSendsNull(t *testing.T) {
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
	c, err := New(srv.URL+"/", "bk_x", "ws", nil)
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	if _, err := c.UpdateEndpoint(ctx, "e", UpdateEndpoint{Name: Ptr("n")}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.UpdateEndpoint(ctx, "e", UpdateEndpoint{ForwardURL: Null[string]()}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.UpdateEndpoint(ctx, "e", UpdateEndpoint{ForwardURL: Value("https://x.test/")}); err != nil {
		t.Fatal(err)
	}
	want := []string{`{"name":"n"}`, `{"forward_url":null}`, `{"forward_url":"https://x.test/"}`}
	for i := range want {
		if bodies[i] != want[i] {
			t.Errorf("body %d = %s, want %s", i, bodies[i], want[i])
		}
	}
}

func TestErrorsCarryTheBodyAndNotFound(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/api/v1/workspaces/ws/forms/gone" {
			w.WriteHeader(http.StatusNotFound)
			_, _ = w.Write([]byte(`{"error":{"code":"not_found","message":"no such form"}}`))
			return
		}
		w.WriteHeader(http.StatusUnprocessableEntity)
		_, _ = w.Write([]byte(`{"error":{"code":"invalid","message":"check the fields","fields":{"name":["is empty"]}}}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "ws", nil)
	_, err := c.GetForm(context.Background(), "gone")
	if !IsNotFound(err) {
		t.Fatalf("want not found, got %v", err)
	}
	_, err = c.CreateForm(context.Background(), CreateForm{})
	if IsNotFound(err) || err == nil {
		t.Fatalf("want a 422, got %v", err)
	}
	if got := err.Error(); got != "bizkit API: 422 invalid: check the fields\n  name: is empty" {
		t.Errorf("message = %q", got)
	}
}

func TestNewRejectsAnEndpointWithoutScheme(t *testing.T) {
	if _, err := New("bizkit.example.com", "k", "w", nil); err == nil {
		t.Fatal("want an error")
	}
}

func TestGetGoalFindsItInTheListOrIsNotFound(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/api/v1/workspaces/ws/analytics/goals" || r.URL.Query().Get("project_id") != "p" {
			t.Errorf("unexpected %s %s", r.Method, r.URL)
		}
		_, _ = w.Write([]byte(`{"items":[{"id":"g1","project_id":"p","name":"Signup","kind":"event","match":"signup_completed","created_at":"2026-11-28T00:00:00Z"}]}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "ws", nil)
	goal, err := c.GetGoal(context.Background(), "p", "g1")
	if err != nil || goal.Name != "Signup" || goal.Match != "signup_completed" {
		t.Fatalf("got %+v, %v", goal, err)
	}
	if _, err := c.GetGoal(context.Background(), "p", "gone"); !IsNotFound(err) {
		t.Fatalf("want not found, got %v", err)
	}
}

func TestInsightPatchLeavesOutAnUnsetQuery(t *testing.T) {
	var body string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		body = string(raw)
		_, _ = w.Write([]byte(`{}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "ws", nil)
	if _, err := c.UpdateInsight(context.Background(), "i", UpdateInsight{Display: Ptr("bar")}); err != nil {
		t.Fatal(err)
	}
	if body != `{"display":"bar"}` {
		t.Errorf("body = %s", body)
	}
}

func TestSequencePatchSendsANullGoalOnlyWhenSet(t *testing.T) {
	var bodies []string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		bodies = append(bodies, string(raw))
		_, _ = w.Write([]byte(`{}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "ws", nil)
	ctx := context.Background()
	if _, err := c.UpdateSequence(ctx, "s", UpdateSequence{Tracking: Ptr(true)}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.UpdateSequence(ctx, "s", UpdateSequence{GoalID: Null[string]()}); err != nil {
		t.Fatal(err)
	}
	want := []string{`{"tracking":true}`, `{"goal_id":null}`}
	for i := range want {
		if bodies[i] != want[i] {
			t.Errorf("body %d = %s, want %s", i, bodies[i], want[i])
		}
	}
}

func TestGetSecretFindsItInTheListOrIsNotFound(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/api/v1/workspaces/ws/extensions/projects/p/secrets" {
			t.Errorf("unexpected %s %s", r.Method, r.URL)
		}
		_, _ = w.Write([]byte(`{"can_save":true,"items":[{"name":"TOKEN","readable":true,"updated_at":"2026-11-28T00:00:00Z"}]}`))
	}))
	defer srv.Close()
	c, _ := New(srv.URL, "bk_x", "ws", nil)
	secret, err := c.GetSecret(context.Background(), "p", "TOKEN")
	if err != nil || !secret.Readable {
		t.Fatalf("got %+v, %v", secret, err)
	}
	if _, err := c.GetSecret(context.Background(), "p", "gone"); !IsNotFound(err) {
		t.Fatalf("want not found, got %v", err)
	}
}
