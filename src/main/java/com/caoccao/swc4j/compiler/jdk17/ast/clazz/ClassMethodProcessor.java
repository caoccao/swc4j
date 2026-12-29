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
import com.caoccao.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateMethod;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstClassMember;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ClassCollector;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Processes class method declarations.
 */
public final class ClassMethodProcessor extends BaseAstProcessor<Swc4jAstClassMethod> {
    /**
     * Constructs a new ClassMethodProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public ClassMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Get the functions of the methods that have the same name in the class file.
     *
     * @param clazz the class
     * @param name  the name in the class file
     * @return the functions with a body
     */
    static List<Swc4jAstFunction> getDeclaredFunctions(Swc4jAstClass clazz, String name) {
        List<Swc4jAstFunction> functions = new ArrayList<>();
        if (clazz != null) {
            for (ISwc4jAstClassMember member : clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod
                        && name.equals(CodeGeneratorUtils.getMethodName(classMethod.getKey()))) {
                    functions.add(classMethod.getFunction());
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod
                        && name.equals(ClassCollector.getPrivateMethodName(clazz, privateMethod.getKey().getName()))) {
                    functions.add(privateMethod.getFunction());
                }
            }
            functions.removeIf(function -> function.getBody().isEmpty());
        }
        return functions;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstClassMethod classMethod,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (classMethod.getFunction().getBody().isEmpty() && !classMethod.isAbstract()) {
            return; // An overload signature has no code
        }
        String name = CodeGeneratorUtils.getMethodName(classMethod.getKey());
        int accessFlags = MemberAccess.of(classMethod.getAccessibility()).getAccessFlag()
                | (classMethod.isStatic() ? MethodGenerationUtils.ACC_STATIC : 0)
                | (classMethod.isAbstract() ? MethodGenerationUtils.ACC_ABSTRACT : 0);
        MethodGenerationUtils.generateFunction(compiler, classWriter, classMethod.getFunction(), accessFlags, name,
                getDeclaredFunctions(classMethod.getParent(Swc4jAstClass.class).orElse(null), name), classMethod);
    }
}
