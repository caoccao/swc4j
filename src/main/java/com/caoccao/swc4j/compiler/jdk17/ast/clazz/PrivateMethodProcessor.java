/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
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

package com.caoccao.swc4j.compiler.jdk17.ast.clazz;

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateMethod;
import com.caoccao.swc4j.ast.enums.Swc4jAstMethodKind;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ClassCollector;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * The type Private method processor.
 */
public final class PrivateMethodProcessor extends BaseAstProcessor<Swc4jAstPrivateMethod> {
    /**
     * Constructs a new PrivateMethodProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public PrivateMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstPrivateMethod privateMethod,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (privateMethod.getFunction().getBody().isEmpty()) {
            return; // An overload signature has no code
        }
        Swc4jAstClass clazz = privateMethod.getParent(Swc4jAstClass.class).orElse(null);
        String privateName = privateMethod.getKey().getName();
        String name = privateMethod.getKind() == Swc4jAstMethodKind.Method
                ? ClassCollector.getPrivateMethodName(clazz, privateName)
                : ClassMethodProcessor.getAccessorName(compiler, classWriter,
                MemberResolver.getPrivateName(privateName), privateMethod.getKind());
        int accessFlags = MemberAccess.PRIVATE.getAccessFlag()
                | (privateMethod.isStatic() ? MethodGenerationUtils.ACC_STATIC : 0);
        MethodGenerationUtils.generateFunction(compiler, classWriter, privateMethod.getFunction(), accessFlags, name,
                ClassMethodProcessor.getDeclaredFunctions(compiler, clazz, name), privateMethod);
    }
}
