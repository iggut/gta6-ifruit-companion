// SPDX-License-Identifier: GPL-3.0-or-later
// Non-conflicting version.dll proxy forwarding all 17 exports to System32\version.dll.
// When loaded by VISE as plugins/ifruit-companion.asi, DllMain does nothing.
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <cwchar>

#include "standalone_host.hpp"

namespace {

INIT_ONCE gLoadOnce = INIT_ONCE_STATIC_INIT;
HMODULE gRealVersion = nullptr;

using GetFileVersionInfoAFn = BOOL(WINAPI *)(LPCSTR, DWORD, DWORD, LPVOID);
using GetFileVersionInfoWFn = BOOL(WINAPI *)(LPCWSTR, DWORD, DWORD, LPVOID);
using GetFileVersionInfoExAFn = BOOL(WINAPI *)(DWORD, LPCSTR, DWORD, DWORD, LPVOID);
using GetFileVersionInfoExWFn = BOOL(WINAPI *)(DWORD, LPCWSTR, DWORD, DWORD, LPVOID);
using GetFileVersionInfoSizeAFn = DWORD(WINAPI *)(LPCSTR, LPDWORD);
using GetFileVersionInfoSizeWFn = DWORD(WINAPI *)(LPCWSTR, LPDWORD);
using GetFileVersionInfoSizeExAFn = DWORD(WINAPI *)(DWORD, LPCSTR, LPDWORD);
using GetFileVersionInfoSizeExWFn = DWORD(WINAPI *)(DWORD, LPCWSTR, LPDWORD);
using GetFileVersionInfoByHandleFn = BOOL(WINAPI *)(DWORD, HANDLE, LPVOID *, PUINT);
using VerFindFileAFn = DWORD(WINAPI *)(DWORD, LPSTR, LPSTR, LPSTR, LPSTR, PUINT, LPSTR, PUINT);
using VerFindFileWFn = DWORD(WINAPI *)(DWORD, LPWSTR, LPWSTR, LPWSTR, LPWSTR, PUINT, LPWSTR, PUINT);
using VerInstallFileAFn = DWORD(WINAPI *)(DWORD, LPSTR, LPSTR, LPSTR, LPSTR, LPSTR, LPSTR, PUINT);
using VerInstallFileWFn = DWORD(WINAPI *)(DWORD, LPWSTR, LPWSTR, LPWSTR, LPWSTR, LPWSTR, LPWSTR, PUINT);
using VerLanguageNameAFn = DWORD(WINAPI *)(DWORD, LPSTR, DWORD);
using VerLanguageNameWFn = DWORD(WINAPI *)(DWORD, LPWSTR, DWORD);
using VerQueryValueAFn = BOOL(WINAPI *)(LPCVOID, LPCSTR, LPVOID *, PUINT);
using VerQueryValueWFn = BOOL(WINAPI *)(LPCVOID, LPCWSTR, LPVOID *, PUINT);

GetFileVersionInfoAFn pGetFileVersionInfoA = nullptr;
GetFileVersionInfoWFn pGetFileVersionInfoW = nullptr;
GetFileVersionInfoExAFn pGetFileVersionInfoExA = nullptr;
GetFileVersionInfoExWFn pGetFileVersionInfoExW = nullptr;
GetFileVersionInfoSizeAFn pGetFileVersionInfoSizeA = nullptr;
GetFileVersionInfoSizeWFn pGetFileVersionInfoSizeW = nullptr;
GetFileVersionInfoSizeExAFn pGetFileVersionInfoSizeExA = nullptr;
GetFileVersionInfoSizeExWFn pGetFileVersionInfoSizeExW = nullptr;
GetFileVersionInfoByHandleFn pGetFileVersionInfoByHandle = nullptr;
VerFindFileAFn pVerFindFileA = nullptr;
VerFindFileWFn pVerFindFileW = nullptr;
VerInstallFileAFn pVerInstallFileA = nullptr;
VerInstallFileWFn pVerInstallFileW = nullptr;
VerLanguageNameAFn pVerLanguageNameA = nullptr;
VerLanguageNameWFn pVerLanguageNameW = nullptr;
VerQueryValueAFn pVerQueryValueA = nullptr;
VerQueryValueWFn pVerQueryValueW = nullptr;

BOOL CALLBACK loadRealVersion(PINIT_ONCE, PVOID, PVOID *) {
    wchar_t sysDir[MAX_PATH]{};
    const UINT n = GetSystemDirectoryW(sysDir, MAX_PATH);
    if (!n || n + 14 >= MAX_PATH)
        return TRUE;
    wcscpy_s(sysDir + n, MAX_PATH - n, L"\\version.dll");
    gRealVersion = LoadLibraryW(sysDir);
    if (!gRealVersion)
        return TRUE;
#define RESOLVE(name) p##name = reinterpret_cast<name##Fn>(GetProcAddress(gRealVersion, #name))
    RESOLVE(GetFileVersionInfoA);
    RESOLVE(GetFileVersionInfoW);
    RESOLVE(GetFileVersionInfoExA);
    RESOLVE(GetFileVersionInfoExW);
    RESOLVE(GetFileVersionInfoSizeA);
    RESOLVE(GetFileVersionInfoSizeW);
    RESOLVE(GetFileVersionInfoSizeExA);
    RESOLVE(GetFileVersionInfoSizeExW);
    RESOLVE(GetFileVersionInfoByHandle);
    RESOLVE(VerFindFileA);
    RESOLVE(VerFindFileW);
    RESOLVE(VerInstallFileA);
    RESOLVE(VerInstallFileW);
    RESOLVE(VerLanguageNameA);
    RESOLVE(VerLanguageNameW);
    RESOLVE(VerQueryValueA);
    RESOLVE(VerQueryValueW);
#undef RESOLVE
    return TRUE;
}

void ensureRealVersion() {
    InitOnceExecuteOnce(&gLoadOnce, loadRealVersion, nullptr, nullptr);
}

bool isLoadedAsVersionProxy(HMODULE self) {
    wchar_t path[MAX_PATH]{};
    const DWORD n = GetModuleFileNameW(self, path, MAX_PATH);
    if (!n || n >= MAX_PATH)
        return false;
    const wchar_t *base = std::wcsrchr(path, L'\\');
    base = base ? base + 1 : path;
    return _wcsicmp(base, L"version.dll") == 0;
}

} // namespace

extern "C" {

BOOL WINAPI GetFileVersionInfoA(LPCSTR lptstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    ensureRealVersion();
    return pGetFileVersionInfoA ? pGetFileVersionInfoA(lptstrFilename, dwHandle, dwLen, lpData) : FALSE;
}

BOOL WINAPI GetFileVersionInfoW(LPCWSTR lptstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    ensureRealVersion();
    return pGetFileVersionInfoW ? pGetFileVersionInfoW(lptstrFilename, dwHandle, dwLen, lpData) : FALSE;
}

BOOL WINAPI GetFileVersionInfoExA(DWORD dwFlags, LPCSTR lpwstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    ensureRealVersion();
    return pGetFileVersionInfoExA ? pGetFileVersionInfoExA(dwFlags, lpwstrFilename, dwHandle, dwLen, lpData) : FALSE;
}

BOOL WINAPI GetFileVersionInfoExW(DWORD dwFlags, LPCWSTR lpwstrFilename, DWORD dwHandle, DWORD dwLen, LPVOID lpData) {
    ensureRealVersion();
    return pGetFileVersionInfoExW ? pGetFileVersionInfoExW(dwFlags, lpwstrFilename, dwHandle, dwLen, lpData) : FALSE;
}

DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR lptstrFilename, LPDWORD lpdwHandle) {
    ensureRealVersion();
    return pGetFileVersionInfoSizeA ? pGetFileVersionInfoSizeA(lptstrFilename, lpdwHandle) : 0;
}

DWORD WINAPI GetFileVersionInfoSizeW(LPCWSTR lptstrFilename, LPDWORD lpdwHandle) {
    ensureRealVersion();
    return pGetFileVersionInfoSizeW ? pGetFileVersionInfoSizeW(lptstrFilename, lpdwHandle) : 0;
}

DWORD WINAPI GetFileVersionInfoSizeExA(DWORD dwFlags, LPCSTR lpwstrFilename, LPDWORD lpdwHandle) {
    ensureRealVersion();
    return pGetFileVersionInfoSizeExA ? pGetFileVersionInfoSizeExA(dwFlags, lpwstrFilename, lpdwHandle) : 0;
}

DWORD WINAPI GetFileVersionInfoSizeExW(DWORD dwFlags, LPCWSTR lpwstrFilename, LPDWORD lpdwHandle) {
    ensureRealVersion();
    return pGetFileVersionInfoSizeExW ? pGetFileVersionInfoSizeExW(dwFlags, lpwstrFilename, lpdwHandle) : 0;
}

BOOL WINAPI GetFileVersionInfoByHandle(DWORD dwFlags, HANDLE hFile, LPVOID *lplpData, PUINT puLen) {
    ensureRealVersion();
    return pGetFileVersionInfoByHandle ? pGetFileVersionInfoByHandle(dwFlags, hFile, lplpData, puLen) : FALSE;
}

DWORD WINAPI VerFindFileA(DWORD uFlags, LPSTR szFileName, LPSTR szWinDir, LPSTR szAppDir,
                          LPSTR szCurDir, PUINT lpuCurDirLen, LPSTR szDestDir, PUINT lpuDestDirLen) {
    ensureRealVersion();
    return pVerFindFileA
               ? pVerFindFileA(uFlags, szFileName, szWinDir, szAppDir, szCurDir, lpuCurDirLen, szDestDir, lpuDestDirLen)
               : 0;
}

DWORD WINAPI VerFindFileW(DWORD uFlags, LPWSTR szFileName, LPWSTR szWinDir, LPWSTR szAppDir,
                          LPWSTR szCurDir, PUINT lpuCurDirLen, LPWSTR szDestDir, PUINT lpuDestDirLen) {
    ensureRealVersion();
    return pVerFindFileW
               ? pVerFindFileW(uFlags, szFileName, szWinDir, szAppDir, szCurDir, lpuCurDirLen, szDestDir, lpuDestDirLen)
               : 0;
}

DWORD WINAPI VerInstallFileA(DWORD uFlags, LPSTR szSrcFileName, LPSTR szDestFileName,
                             LPSTR szSrcDir, LPSTR szDestDir, LPSTR szCurDir,
                             LPSTR szTmpFile, PUINT lpuTmpFileLen) {
    ensureRealVersion();
    return pVerInstallFileA
               ? pVerInstallFileA(uFlags, szSrcFileName, szDestFileName, szSrcDir, szDestDir, szCurDir, szTmpFile, lpuTmpFileLen)
               : 0;
}

DWORD WINAPI VerInstallFileW(DWORD uFlags, LPWSTR szSrcFileName, LPWSTR szDestFileName,
                             LPWSTR szSrcDir, LPWSTR szDestDir, LPWSTR szCurDir,
                             LPWSTR szTmpFile, PUINT lpuTmpFileLen) {
    ensureRealVersion();
    return pVerInstallFileW
               ? pVerInstallFileW(uFlags, szSrcFileName, szDestFileName, szSrcDir, szDestDir, szCurDir, szTmpFile, lpuTmpFileLen)
               : 0;
}

DWORD WINAPI VerLanguageNameA(DWORD wLang, LPSTR szLang, DWORD cchLang) {
    ensureRealVersion();
    return pVerLanguageNameA ? pVerLanguageNameA(wLang, szLang, cchLang) : 0;
}

DWORD WINAPI VerLanguageNameW(DWORD wLang, LPWSTR szLang, DWORD cchLang) {
    ensureRealVersion();
    return pVerLanguageNameW ? pVerLanguageNameW(wLang, szLang, cchLang) : 0;
}

BOOL WINAPI VerQueryValueA(LPCVOID pBlock, LPCSTR lpSubBlock, LPVOID *lplpBuffer, PUINT puLen) {
    ensureRealVersion();
    return pVerQueryValueA ? pVerQueryValueA(pBlock, lpSubBlock, lplpBuffer, puLen) : FALSE;
}

BOOL WINAPI VerQueryValueW(LPCVOID pBlock, LPCWSTR lpSubBlock, LPVOID *lplpBuffer, PUINT puLen) {
    ensureRealVersion();
    return pVerQueryValueW ? pVerQueryValueW(pBlock, lpSubBlock, lplpBuffer, puLen) : FALSE;
}

} // extern "C"

BOOL WINAPI DllMain(HINSTANCE hinst, DWORD reason, LPVOID reserved) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(hinst);
        if (isLoadedAsVersionProxy(hinst))
            standaloneStartAsync(hinst);
    } else if (reason == DLL_PROCESS_DETACH && reserved == nullptr) {
        standaloneShutdown();
    }
    return TRUE;
}
