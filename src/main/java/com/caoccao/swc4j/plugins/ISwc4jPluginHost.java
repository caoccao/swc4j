/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.plugins;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstProgram;
import com.caoccao.swc4j.jni2rust.Jni2RustClass;
import com.caoccao.swc4j.jni2rust.Jni2RustFilePath;
import com.caoccao.swc4j.jni2rust.Jni2RustMethod;

/**
 * Interface for plugin hosts that can process AST programs.
 */
@Jni2RustClass(filePath = Jni2RustFilePath.PluginUtils)
public interface ISwc4jPluginHost {
    /**
     * Processes the given AST program.
     * Applications that edit strings, numbers, JSX text or template elements are responsible for keeping {@code raw} consistent with {@code value} or {@code cooked}.
     *
     * @param program the AST program
     * @return {@code true} to use the edited program or {@code false} to keep the original program
     */
    @Jni2RustMethod
    boolean process(ISwc4jAstProgram<?> program);
}
